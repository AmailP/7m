//! Parity of the input shaping: what today's code makes of scripted input, recorded bit for
//! bit per car and case, so that a change of its structure can be proven to change nothing.
//!
//! **The seam.** The cases (`cases`) are plain data: arrays of `Seg`, the driver's input and
//! the car's motion over some milliseconds. `run_case` turns one into ticks and calls
//!
//! ```text
//! step(&RawInput, &Profile) -> Controls
//! ```
//!
//! once per tick; it knows nothing of what shapes the input. Which code that is, is decided
//! in one place, `today`: a fresh controller for one car's figures (`Figures`), wrapped in
//! such a closure. To put another implementation through the same cases, write a second function
//! with `today`'s signature and give it to `traces`; the recorded file must still match.
//! There is no physics in it: `Profile` is scripted, so a trace changes only with the
//! shaping; its figures are the frozen ones (`Settings::fixture`), so tuning the game's leaves
//! the record as it is. What `SimCar::shape_input` adds around the controller is held by a
//! test of its own (`the_sim_fills_the_cars_side_as_the_cases_do`) and by the
//! case `SHIFTS`, which runs through `shape_input` itself.
//!
//! **The record** is `controls_parity.json`: per car and case the 64-bit FNV-1a hash of
//! every tick's `Controls` (the f64 bits), and for diagnosis the values at `SAMPLES` and at
//! the end, rounded to six decimals. A deliberate change of the shaping records it anew:
//! `M7_RECORD_CONTROLS_PARITY=1 cargo test --release -p m7-app -- controls_parity`.
//! The hashes are of a macOS build on Apple silicon: the shaping uses `powf`, `atan`, `cos`,
//! `exp_m1` and `ln_1p` of the system's maths library, which differs in the last digits
//! elsewhere (as for the roadster's regression trace), so they are compared there alone.
//!
//! **On every system** the same traces are held within a tolerance too: `controls_values.txt`
//! has, per car and case, the averages of every tick's `Controls` (`near.rs`), written with
//! the record, or alone with `M7_RECORD_CONTROLS_VALUES=1`. `wheel_to_steer` is plain arithmetic: its hash holds everywhere.

use crate::cars::CarKind;
use crate::controls::settings::Settings;
use crate::controls::shaping::curve::{Control, Curve, Response};
use crate::controls::shaping::{Aids, RawInput};
use crate::controls::{slip_rate_of, CarSide, Controller, Scripted};
use crate::near::{differs, Kept, Near, EXACT_HERE};
use crate::sim::{Sim, DT};
use crate::sim_car::SimCar;
use crate::wheel::{wheel_to_steer, WheelSettings};
use m7_physics::{Car, Controls};
use serde_json::Value;
use std::fmt::Write;

const RECORDED: &str = include_str!("controls_parity.json");
const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/controls_parity.json");

/// The same traces as averages, one line each: words, the two averages, car | case.
const VALUES: &str = include_str!("controls_values.txt");
const VALUES_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/controls_values.txt");
/// How far those averages may be, of values between -1 and 1. A portable maths library in
/// place of macOS's moved 113 of the 518 hashes, no value by more than 3.3e-16 (measured on
/// 25 December 2026); this is thirty times that (assumed margin). One tick of the longest
/// case off by 5e-10 of full steer is seen.
const TOLERANCE: f64 = 1e-14;
/// How many of its last digits a car's full lock may be away on another system: `Car::new` works
/// it out of the steering's geometry with the system's own sines. On the keys at 10 m/s the
/// steering turns in at 1.1 and returns at 2.5 a second, so 25 ticks out take 11 back (400 and
/// 176 in the case) and meet in the centre, and the last digit says on which side: the rate
/// changes one tick sooner or later, and the average moves by 1e-5. GitHub's Linux machine gave
/// la Gipippa's trace of a lock 2 or 3 digits smaller, to the last bit of the averages
/// (29 December 2026); 4 is a choice above that.
const LOCK_DIGITS: i64 = 4;

/// Ticks [ms] whose values are kept beside the hash; every case is longer.
const SAMPLES: [usize; 5] = [100, 500, 1000, 2000, 3000];

/// The car's motion and the driver's switches in one tick: all the shaping reads besides
/// the `RawInput` and the car's own figures.
#[derive(Clone, Copy, Debug)]
struct Profile {
    /// Forward speed [m/s], negative in reverse.
    speed: f64,
    /// The larger slip ratio of the watched driven wheels.
    rear_slip: f64,
    /// Mean slip angles [rad].
    rear_alpha: f64,
    front_alpha: f64,
    /// Body-slip rate [rad/s].
    slip_rate: f64,
    aid: bool,
    flick: bool,
    /// The car is put down anew just before this tick.
    reset: bool,
}

/// A car's figures the shaping reads, as `SimCar::shape_input` takes them.
#[derive(Clone, Copy, Debug)]
struct Figures {
    full_lock_deg: f64,
    wheel_turn_deg: f64,
    wheelbase: f64,
}

/// Every car of the table on its default setup, and the roadster with 90 mm of rack travel
/// (the drift setup's), whose lock is well over the one the limits are calibrated on.
fn cars() -> Vec<(String, Figures)> {
    let figures = |k: CarKind, car: &Car| Figures {
        full_lock_deg: car.info().full_lock_deg.abs(),
        wheel_turn_deg: k.wheel_turn_deg(car.params()),
        wheelbase: car.params().wheelbase,
    };
    let mut all: Vec<_> = CarKind::ALL
        .into_iter()
        .map(|k| (k.key().to_string(), figures(k, &Car::new(k.params()))))
        .collect();
    let k = CarKind::Scheggia;
    let mut p = k.params();
    p.steering.rack_travel = 0.09;
    all.push(("scheggia, long rack".to_string(), figures(k, &Car::new(p))));
    all
}

/// Today's shaping behind the seam: the cars' controller, `Scripted`, told and shown the car
/// as `SimCar::shape_input` does.
fn today(car: &Figures) -> Box<dyn FnMut(&RawInput, &Profile) -> Controls> {
    let car = *car;
    let mut s = Scripted::new(crate::controls::shaping::BASE_LOCK_DEG, Settings::fixture());
    Box::new(move |raw, p| {
        if p.reset {
            s.reset();
        }
        let aids = Aids {
            traction: p.aid,
            flick: p.flick,
        };
        s.set(raw, aids);
        let side = CarSide {
            wheel_turn_deg: car.wheel_turn_deg,
            full_lock_deg: car.full_lock_deg,
            wheelbase_m: car.wheelbase,
            speed: p.speed,
            front_alpha: p.front_alpha,
            rear_alpha: p.rear_alpha,
            rear_slip: p.rear_slip,
            slip_rate: p.slip_rate,
        };
        s.step(&side, DT)
    })
}

// ---- The cases -------------------------------------------------------------------------

/// What steers.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hands {
    Keys,
    /// `Seg::steer` is the stick's travel, through the gamepad's default curve.
    Stick,
    /// The same without the travel (scripts and recordings).
    Script,
    /// A finger: linear, with its travel.
    Touch,
    /// `Seg::steer` is the wheel's axis, through `wheel_to_steer` and a wheel's curve.
    Wheel,
    /// Both flags set (no device does this): the wheel wins.
    WheelAndStick,
}

/// What works the pedals.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Feet {
    Keys,
    /// Triggers, through the gamepad's default curve.
    Triggers,
    /// Wheel pedals, through a wheel's brake exponent and curve.
    Pedals,
}

/// The driver's switches and the reset, thrown at the start of a segment.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Switch {
    None,
    Aid(bool),
    Flick(bool),
    Reset,
}

/// Some milliseconds of driving. Each `[from, to]` runs linearly over the segment.
#[derive(Clone, Copy, Debug)]
struct Seg {
    ms: usize,
    steer: [f64; 2],
    throttle: [f64; 2],
    brake: [f64; 2],
    clutch: [f64; 2],
    handbrake: f64,
    /// Added to the case's speed [m/s].
    faster: [f64; 2],
    /// Slip ratio of the driven wheels in a case with wheelspin.
    spin: [f64; 2],
    /// Slip angles [deg] and body-slip rate [rad/s].
    rear: [f64; 2],
    front: [f64; 2],
    slip_rate: [f64; 2],
    /// Another device than the case's, for this segment.
    hands: Option<Hands>,
    feet: Option<Feet>,
    switch: Switch,
}

const fn at(x: f64) -> [f64; 2] {
    [x, x]
}

/// Nothing pressed, driving straight.
const IDLE: Seg = Seg {
    ms: 400,
    steer: at(0.0),
    throttle: at(0.0),
    brake: at(0.0),
    clutch: at(0.0),
    handbrake: 0.0,
    faster: at(0.0),
    spin: at(0.0),
    rear: at(0.0),
    front: at(0.0),
    slip_rate: at(0.0),
    hands: None,
    feet: None,
    switch: Switch::None,
};

const fn steer(ms: usize, from: f64, to: f64) -> Seg {
    Seg {
        ms,
        steer: [from, to],
        ..IDLE
    }
}

const fn throttle(ms: usize, x: f64) -> Seg {
    Seg {
        ms,
        throttle: at(x),
        ..IDLE
    }
}

const fn brake(ms: usize, x: f64) -> Seg {
    Seg {
        ms,
        brake: at(x),
        ..IDLE
    }
}

/// Keys: taps of 30, 60, 120 and 250 ms each way, a long hold, reversals (with the tail out,
/// which the keys do not heed), and values past the ends.
const KEYS_STEER: &[Seg] = &[
    steer(50, 0.0, 0.0),
    steer(30, -1.0, -1.0),
    IDLE,
    steer(30, 1.0, 1.0),
    IDLE,
    steer(60, -1.0, -1.0),
    IDLE,
    steer(60, 1.0, 1.0),
    IDLE,
    steer(120, -1.0, -1.0),
    IDLE,
    steer(120, 1.0, 1.0),
    IDLE,
    steer(250, -1.0, -1.0),
    IDLE,
    steer(250, 1.0, 1.0),
    IDLE,
    steer(1500, 1.0, 1.0),
    steer(800, 0.0, 0.0),
    steer(400, -1.0, -1.0),
    Seg {
        rear: at(10.0),
        front: at(-3.0),
        slip_rate: at(0.5),
        ..steer(400, 1.0, 1.0)
    },
    Seg {
        rear: at(-10.0),
        front: at(3.0),
        slip_rate: at(-0.5),
        ..steer(200, -1.0, -1.0)
    },
    steer(200, 1.3, 1.3),
    steer(500, 0.0, 0.0),
];

/// How far the recorded cases press the brake: part of the record, whatever the brake key's
/// setting is (`KeyBrake::full_press`).
const CASE_BRAKE: f64 = 0.7;

/// Keys: throttle and brake taps and holds, wheels that spin up, spin hard and grip again
/// (`Seg::spin`), both pedals at once, the handbrake, the clutch.
const KEYS_PEDALS: &[Seg] = &[
    throttle(30, 1.0),
    IDLE,
    throttle(60, 1.0),
    IDLE,
    Seg {
        spin: at(0.12),
        ..throttle(120, 1.0)
    },
    IDLE,
    Seg {
        spin: at(0.2),
        ..throttle(250, 1.0)
    },
    Seg { ms: 200, ..IDLE },
    throttle(300, 1.0),
    Seg {
        spin: [0.0, 0.3],
        ..throttle(300, 1.0)
    },
    Seg {
        spin: [0.3, 0.8],
        ..throttle(300, 1.0)
    },
    Seg {
        spin: at(0.8),
        ..throttle(200, 1.0)
    },
    Seg {
        spin: [0.2, 0.0],
        ..throttle(200, 1.0)
    },
    throttle(1000, 1.0),
    IDLE,
    brake(30, CASE_BRAKE),
    IDLE,
    brake(60, CASE_BRAKE),
    IDLE,
    brake(120, CASE_BRAKE),
    IDLE,
    brake(250, CASE_BRAKE),
    IDLE,
    Seg {
        spin: at(-0.2),
        ..brake(800, CASE_BRAKE)
    },
    Seg {
        throttle: at(1.0),
        ..brake(300, CASE_BRAKE)
    },
    Seg {
        ms: 50,
        handbrake: 1.0,
        ..IDLE
    },
    Seg { ms: 200, ..IDLE },
    Seg {
        ms: 300,
        handbrake: 1.0,
        clutch: [0.0, 1.0],
        ..IDLE
    },
    Seg {
        ms: 300,
        clutch: [1.2, -0.2],
        ..IDLE
    },
    Seg {
        throttle: at(1.4),
        handbrake: 1.5,
        ..brake(300, 1.5)
    },
    Seg {
        throttle: at(-0.4),
        handbrake: -0.5,
        ..brake(300, -0.5)
    },
];

/// Stick, the tail in (`rear` 0): steps to 0.2, 0.5 and 1 and back, a reversal, slow and
/// quick ramps, flicks to the edge, a quick move to the middle, a quick way back from a
/// held angle; with the car rotating against its path in places (the catch at speed).
const STICK_STEER: &[Seg] = &[
    steer(50, 0.0, 0.0),
    steer(300, 0.2, 0.2),
    steer(300, 0.0, 0.0),
    steer(400, -0.5, -0.5),
    steer(300, 0.0, 0.0),
    steer(600, 1.0, 1.0),
    steer(600, -1.0, -1.0),
    steer(500, 0.0, 0.0),
    // Slowly to the edge, and just inside it again.
    steer(1000, 0.0, 1.0),
    steer(100, 1.0, 0.8),
    steer(500, 0.8, 0.8),
    steer(300, 0.8, -0.8),
    steer(300, -0.8, 0.0),
    // Flicks.
    steer(80, 1.0, 1.0),
    steer(300, 0.0, 0.0),
    steer(40, -0.9, -0.9),
    steer(60, 0.0, 0.0),
    steer(80, -1.0, -1.0),
    steer(400, 0.0, 0.0),
    // Quickly to the middle, held, quickly back.
    steer(500, 0.6, 0.6),
    steer(400, 0.1, 0.1),
    Seg {
        slip_rate: [0.0, 0.6],
        front: [0.0, 3.0],
        ..steer(400, 0.3, 0.3)
    },
    Seg {
        slip_rate: [0.6, -0.8],
        front: [3.0, -3.0],
        ..steer(400, 0.0, 0.0)
    },
    steer(200, 1.4, 1.4),
    steer(400, 0.0, 0.0),
];

/// Stick, slides: the tail goes out and comes back each way, the stick into the turn, at
/// the middle, on opposite lock and held at the edge past the end of the slide; then a spin
/// (the car sideways and backwards: the forward speed's cosine at 0).
const STICK_SLIDE: &[Seg] = &[
    steer(200, 0.4, 0.4),
    Seg {
        rear: [0.0, 6.0],
        front: [1.0, 4.0],
        slip_rate: [0.0, 0.5],
        ..steer(300, 0.4, 0.4)
    },
    Seg {
        rear: [6.0, 18.0],
        front: [4.0, 2.0],
        slip_rate: [0.5, 0.9],
        ..steer(300, 0.4, -0.6)
    },
    Seg {
        rear: at(18.0),
        front: [2.0, -4.0],
        slip_rate: [0.9, 0.0],
        ..steer(400, -1.0, -1.0)
    },
    Seg {
        rear: [18.0, 10.0],
        front: [-4.0, 0.0],
        slip_rate: [0.0, -0.7],
        ..steer(300, 0.0, 0.0)
    },
    Seg {
        rear: [10.0, 0.0],
        front: [0.0, 1.0],
        slip_rate: [-0.7, -0.2],
        ..steer(500, -1.0, -1.0)
    },
    // Still at the edge from the slide: no flick; let go, and a new one.
    steer(300, -1.0, -1.0),
    steer(200, 0.0, 0.0),
    steer(100, -1.0, -1.0),
    // A flick the slide ends.
    Seg {
        rear: [0.0, -12.0],
        front: [0.0, -5.0],
        slip_rate: [0.0, -1.0],
        ..steer(300, -1.0, -1.0)
    },
    Seg {
        rear: at(-12.0),
        front: [-5.0, 3.0],
        slip_rate: [-1.0, 0.3],
        ..steer(400, 0.7, 0.7)
    },
    Seg {
        rear: [-12.0, 0.0],
        front: [3.0, 0.0],
        slip_rate: [0.3, 0.8],
        ..steer(400, 0.7, 0.0)
    },
    steer(300, 0.0, 0.0),
    Seg {
        rear: [0.0, 120.0],
        front: [0.0, 60.0],
        slip_rate: [0.0, 4.0],
        ..steer(500, 1.0, 1.0)
    },
    Seg {
        rear: [120.0, -30.0],
        front: [60.0, -60.0],
        slip_rate: [4.0, -4.0],
        ..steer(500, -1.0, 1.0)
    },
    steer(400, 0.0, 0.0),
];

/// Triggers: steps and ramps of both, with the wheels spinning (no cap on this path).
const TRIGGERS: &[Seg] = &[
    throttle(200, 0.25),
    throttle(200, 0.5),
    throttle(200, 1.0),
    throttle(200, 0.0),
    Seg {
        throttle: [0.0, 1.0],
        spin: at(0.6),
        ..throttle(800, 0.0)
    },
    Seg {
        throttle: [1.0, 0.0],
        ..throttle(100, 0.0)
    },
    brake(200, 0.3),
    brake(200, 1.0),
    brake(200, 0.0),
    Seg {
        brake: [0.0, 1.0],
        ..brake(500, 0.0)
    },
    Seg {
        throttle: at(0.6),
        handbrake: 1.0,
        ..brake(200, 0.6)
    },
    IDLE,
];

/// Any device through all speeds, 0 to 60 m/s and back, then in reverse.
const SWEEP: &[Seg] = &[
    Seg {
        faster: [0.0, 60.0],
        slip_rate: at(0.3),
        ..steer(1500, 0.7, 0.7)
    },
    Seg {
        faster: [60.0, 0.0],
        slip_rate: at(-0.3),
        rear: at(6.0),
        ..steer(1500, -0.7, -0.7)
    },
    Seg {
        faster: [0.0, -10.0],
        rear: at(6.0),
        ..steer(500, 1.0, 1.0)
    },
    Seg {
        faster: at(-10.0),
        ..steer(500, 0.0, 0.0)
    },
];

/// Wheel and pedals: the whole axis slowly and by steps (past the car's lock at both
/// ends), pedals and clutch by ramps and steps, with wheelspin and slides, which this path
/// does not heed.
const WHEEL: &[Seg] = &[
    Seg {
        throttle: [0.0, 1.0],
        ..steer(1000, -1.0, 1.0)
    },
    Seg {
        brake: [0.0, 1.0],
        ..steer(300, 0.2, 0.2)
    },
    Seg {
        throttle: at(1.0),
        spin: at(0.8),
        rear: at(15.0),
        front: at(5.0),
        slip_rate: at(1.0),
        ..steer(500, -0.35, -0.3)
    },
    Seg {
        clutch: [0.0, 1.0],
        throttle: at(0.4),
        ..steer(300, 0.05, 0.05)
    },
    Seg {
        clutch: [1.0, 0.0],
        handbrake: 1.0,
        ..steer(300, 1.0, -1.0)
    },
    Seg {
        brake: at(0.45),
        throttle: at(0.15),
        ..steer(800, 0.01, -0.01)
    },
];

/// The devices handed over in the middle of a movement, the switches thrown and the car
/// reset while the shaping is busy: what one path leaves behind for the next.
const HANDOVER: &[Seg] = &[
    // A flick, taken over by the wheel, and back on the stick, still at the edge.
    steer(60, 1.0, 1.0),
    Seg {
        hands: Some(Hands::Wheel),
        feet: Some(Feet::Pedals),
        throttle: at(0.7),
        ..steer(200, 0.3, 0.3)
    },
    steer(200, 1.0, 1.0),
    Seg {
        hands: Some(Hands::Keys),
        feet: Some(Feet::Keys),
        throttle: at(1.0),
        spin: at(0.7),
        ..steer(300, -1.0, -1.0)
    },
    // The cap is low: the triggers leave it, the wheel's pedals lift it.
    Seg {
        throttle: at(0.8),
        ..steer(150, -0.5, -0.5)
    },
    Seg {
        feet: Some(Feet::Keys),
        throttle: at(1.0),
        ..steer(100, -0.5, -0.5)
    },
    Seg {
        feet: Some(Feet::Pedals),
        throttle: at(1.0),
        hands: Some(Hands::WheelAndStick),
        ..steer(50, 0.5, 0.5)
    },
    Seg {
        feet: Some(Feet::Keys),
        throttle: at(1.0),
        ..steer(100, 0.9, 0.9)
    },
    // Switches while the stick flicks and while a slide is caught.
    Seg {
        switch: Switch::Flick(false),
        ..steer(100, 0.9, 0.9)
    },
    Seg {
        switch: Switch::Flick(true),
        ..steer(100, 0.9, 0.9)
    },
    Seg {
        switch: Switch::Aid(false),
        ..steer(200, 0.9, 0.9)
    },
    Seg {
        rear: at(10.0),
        slip_rate: at(-0.5),
        ..steer(200, -1.0, -1.0)
    },
    Seg {
        switch: Switch::Aid(true),
        rear: at(10.0),
        slip_rate: at(-0.5),
        ..steer(200, -1.0, -1.0)
    },
    // Reset with everything on, and the aid's cap low.
    Seg {
        feet: Some(Feet::Keys),
        throttle: at(1.0),
        spin: at(0.9),
        handbrake: 1.0,
        ..steer(300, 1.0, 1.0)
    },
    Seg {
        switch: Switch::Reset,
        feet: Some(Feet::Keys),
        throttle: at(1.0),
        ..steer(300, 1.0, 1.0)
    },
    Seg {
        switch: Switch::Reset,
        ..steer(200, -0.5, -0.5)
    },
    // The aid off lifts the cap at once.
    Seg {
        feet: Some(Feet::Keys),
        throttle: at(1.0),
        spin: at(0.9),
        hands: Some(Hands::Keys),
        ..steer(200, 1.0, 1.0)
    },
    Seg {
        switch: Switch::Aid(false),
        feet: Some(Feet::Keys),
        throttle: at(1.0),
        spin: at(0.9),
        hands: Some(Hands::Keys),
        ..steer(200, 1.0, 1.0)
    },
    // The game's touch layer turns the flick off while a finger steers.
    Seg {
        switch: Switch::Flick(false),
        hands: Some(Hands::Touch),
        ..steer(200, 1.0, -1.0)
    },
];

/// The speeds of the cases [m/s].
const SPEEDS: [f64; 4] = [0.0, 10.0, 25.0, 45.0];

struct Case {
    name: String,
    hands: Hands,
    feet: Feet,
    aid: bool,
    flick: bool,
    spin: bool,
    speed: f64,
    segs: &'static [Seg],
}

fn cases() -> Vec<Case> {
    fn case(what: &str, hands: Hands, feet: Feet, speed: f64, segs: &'static [Seg]) -> Case {
        Case {
            name: format!("{what}, {speed} m/s"),
            hands,
            feet,
            aid: true,
            flick: true,
            spin: true,
            speed,
            segs,
        }
    }
    let named = |mut c: Case, aid: bool, flick: Option<bool>, spin: Option<bool>| {
        c.aid = aid;
        c.name += if aid { ", aid" } else { ", no aid" };
        if let Some(f) = flick {
            c.flick = f;
            c.name += if f { ", flick" } else { ", no flick" };
        }
        if let Some(s) = spin {
            c.spin = s;
            c.name += if s { ", wheelspin" } else { ", no wheelspin" };
        }
        c
    };
    let mut all = Vec::new();
    for v in SPEEDS {
        for aid in [true, false] {
            let c = case("keys: steering", Hands::Keys, Feet::Keys, v, KEYS_STEER);
            all.push(named(c, aid, None, None));
            for spin in [true, false] {
                let c = case("keys: pedals", Hands::Keys, Feet::Keys, v, KEYS_PEDALS);
                all.push(named(c, aid, None, Some(spin)));
            }
            for flick in [true, false] {
                let c = case(
                    "stick: steering",
                    Hands::Stick,
                    Feet::Triggers,
                    v,
                    STICK_STEER,
                );
                all.push(named(c, aid, Some(flick), None));
                let c = case(
                    "stick: slides",
                    Hands::Stick,
                    Feet::Triggers,
                    v,
                    STICK_SLIDE,
                );
                all.push(named(c, aid, Some(flick), None));
            }
        }
        all.push(case(
            "stick: triggers",
            Hands::Stick,
            Feet::Triggers,
            v,
            TRIGGERS,
        ));
        all.push(case("wheel", Hands::Wheel, Feet::Pedals, v, WHEEL));
        all.push(case("handover", Hands::Stick, Feet::Triggers, v, HANDOVER));
    }
    let script = case(
        "script: stick without travel",
        Hands::Script,
        Feet::Triggers,
        25.0,
        STICK_STEER,
    );
    all.push(script);
    let mut touch = case(
        "touch: steering",
        Hands::Touch,
        Feet::Triggers,
        25.0,
        STICK_STEER,
    );
    touch.flick = false;
    all.push(touch);
    for (what, hands, feet) in [
        ("keys: all speeds from", Hands::Keys, Feet::Keys),
        ("stick: all speeds from", Hands::Stick, Feet::Triggers),
        ("wheel: all speeds from", Hands::Wheel, Feet::Pedals),
    ] {
        all.push(case(what, hands, feet, 0.0, SWEEP));
    }
    all
}

/// The raw input of a device position, as `input::gather_input` makes it.
fn raw_input(hands: Hands, feet: Feet, steer: f64, throttle: f64, brake: f64) -> RawInput {
    let mut r = RawInput::default();
    match hands {
        Hands::Keys => r.steer = steer,
        Hands::Stick | Hands::Script => {
            r.steer = Curve::PAD.apply_signed(steer);
            r.stick_travel = (hands == Hands::Stick).then_some(steer);
            r.analog_steer = true;
        }
        Hands::Touch => {
            r.steer = steer;
            r.stick_travel = Some(steer);
            r.analog_steer = true;
        }
        Hands::Wheel | Hands::WheelAndStick => {
            let x = wheel_to_steer(steer as f32, &WheelSettings::default());
            r.steer = Response::LINEAR.get(Control::Steer).apply_signed(x);
            r.direct_steer = true;
            r.analog_steer = hands == Hands::WheelAndStick;
        }
    }
    match feet {
        Feet::Keys => (r.throttle, r.brake) = (throttle, brake),
        Feet::Triggers => {
            r.throttle = Curve::PAD.apply(throttle);
            r.brake = Curve::PAD.apply(brake);
            r.analog_pedals = true;
        }
        Feet::Pedals => {
            let gamma = WheelSettings::default().brake_gamma as f64;
            let resp = Response::LINEAR;
            r.throttle = resp.get(Control::Throttle).apply(throttle);
            r.brake = resp.get(Control::Brake).apply(brake.powf(gamma));
            r.direct_pedals = true;
        }
    }
    r
}

/// Put one case through `step`, one call per tick.
fn run_case(case: &Case, mut step: impl FnMut(&RawInput, &Profile) -> Controls) -> Trace {
    let mut trace = Trace::new();
    let (mut aid, mut flick) = (case.aid, case.flick);
    for seg in case.segs {
        match seg.switch {
            Switch::Aid(on) => aid = on,
            Switch::Flick(on) => flick = on,
            Switch::None | Switch::Reset => {}
        }
        for i in 0..seg.ms {
            let x = |[a, b]: [f64; 2]| a + (b - a) * (i as f64 / seg.ms as f64);
            let mut raw = raw_input(
                seg.hands.unwrap_or(case.hands),
                seg.feet.unwrap_or(case.feet),
                x(seg.steer),
                x(seg.throttle),
                x(seg.brake),
            );
            raw.handbrake = seg.handbrake;
            raw.clutch = x(seg.clutch);
            let profile = Profile {
                speed: case.speed + x(seg.faster),
                rear_slip: if case.spin { x(seg.spin) } else { 0.0 },
                rear_alpha: x(seg.rear).to_radians(),
                front_alpha: x(seg.front).to_radians(),
                slip_rate: x(seg.slip_rate),
                aid,
                flick,
                reset: i == 0 && seg.switch == Switch::Reset,
            };
            trace.push(&step(&raw, &profile));
        }
    }
    trace
}

// ---- What is recorded ------------------------------------------------------------------

/// FNV-1a over 64-bit words, and the values kept for diagnosis.
struct Trace {
    hash: u64,
    ticks: usize,
    samples: Vec<[f64; 5]>,
    last: [f64; 5],
    near: Near,
}

impl Trace {
    fn new() -> Trace {
        Trace {
            hash: 0xcbf2_9ce4_8422_2325,
            ticks: 0,
            samples: Vec::new(),
            last: [0.0; 5],
            near: Near::default(),
        }
    }

    fn word(&mut self, w: u64) {
        for b in w.to_le_bytes() {
            self.hash ^= b as u64;
            self.hash = self.hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn push(&mut self, c: &Controls) {
        self.last = [c.steer, c.throttle, c.brake, c.clutch, c.handbrake];
        for v in self.last {
            self.word(v.to_bits());
            self.near.f(v);
        }
        self.near
            .word(c.shift_up as u64 | (c.shift_down as u64) << 1);
        self.word(c.shift_up as u64 | (c.shift_down as u64) << 1);
        if SAMPLES.contains(&self.ticks) {
            self.samples.push(self.last);
        }
        self.ticks += 1;
    }

    /// The values at `SAMPLES` and at the end, rounded.
    fn rows(&self) -> Vec<[f64; 5]> {
        let mut rows = self.samples.clone();
        rows.push(self.last);
        for v in rows.iter_mut().flatten() {
            // (+ 0.0: no "-0".)
            *v = (*v * 1e6).round() / 1e6 + 0.0;
        }
        rows
    }
}

type Traces = Vec<(String, String, Trace)>;

/// Every case on every car through the shaping `make` builds for a car's figures.
fn traces(
    cars: &[(String, Figures)],
    make: impl Fn(&Figures) -> Box<dyn FnMut(&RawInput, &Profile) -> Controls>,
) -> Traces {
    let cases = cases();
    let mut out = Vec::new();
    for (car, figures) in cars {
        for case in &cases {
            let t = run_case(case, make(figures));
            assert!(t.ticks > SAMPLES[4], "{} is too short", case.name);
            assert!(t.last.iter().all(|v| v.is_finite()), "{car}, {}", case.name);
            out.push((car.clone(), case.name.clone(), t));
        }
    }
    out
}

/// The case that runs through `SimCar::shape_input` itself.
const SHIFTS: &str = "shifts queued on the standing car";

/// The queued shifts and neutral of a car that stands and is not stepped: each is true for
/// one tick, up before down, and neutral drops what was queued.
fn shifts(sc: &mut SimCar) -> Trace {
    let mut trace = Trace::new();
    let (mut ups, mut downs) = (0, 0);
    for i in 0..=SAMPLES[4] {
        match i {
            50 => sc.queue_shift(true),
            200 => {
                sc.queue_shift(false);
                sc.queue_shift(true);
                sc.queue_shift(true);
            }
            400 => {
                sc.queue_shift(true);
                sc.queue_shift(false);
                sc.queue_neutral();
            }
            600 => {
                sc.queue_neutral();
                sc.queue_shift(false);
            }
            _ => {}
        }
        let raw = RawInput {
            throttle: (i % 500 < 100) as u32 as f64,
            clutch: (i % 300 < 50) as u32 as f64,
            ..Default::default()
        };
        let c = sc.shape_input(&raw, Aids::default());
        ups += c.shift_up as u32;
        downs += c.shift_down as u32;
        trace.push(&c);
    }
    assert_eq!((ups, downs), (3, 2), "one tick per queued shift");
    trace
}

/// `wheel_to_steer` over a grid of axis values, on the default settings and on others.
fn wheel_grid() -> u64 {
    let mut t = Trace::new();
    let base = WheelSettings::default();
    for (range_deg, lock_deg) in [
        (base.range_deg, base.lock_deg),
        (900.0, 900.0),
        (270.0, 612.0),
        (1080.0, 0.0),
    ] {
        let s = WheelSettings {
            range_deg,
            lock_deg,
            ..base
        };
        for i in -1200..=1200 {
            t.word(wheel_to_steer(i as f32 / 1000.0, &s).to_bits());
        }
    }
    t.hash
}

fn everything() -> (Traces, u64) {
    let mut all = traces(&cars(), today);
    let mut sim = Sim::new();
    for kind in CarKind::ALL {
        sim.set_car(0, kind);
        let t = shifts(&mut sim.cars[0]);
        all.push((kind.key().to_string(), SHIFTS.to_string(), t));
    }
    (all, wheel_grid())
}

/// The file's text: one line per car and case.
fn to_text(all: &Traces, wheel: u64) -> String {
    let mut s = String::from("{\n");
    let _ = writeln!(
        s,
        "\"about\": \"Recorded by controls_parity.rs on macOS, Apple silicon. Rows: steer, throttle, brake, clutch, handbrake at ticks {SAMPLES:?} and at the end.\","
    );
    let _ = writeln!(s, "\"wheel_to_steer\": \"{wheel:016x}\",");
    s += "\"cases\": [\n";
    for (i, (car, case, t)) in all.iter().enumerate() {
        let end = if i + 1 == all.len() { "" } else { "," };
        let rows = serde_json::to_string(&t.rows()).unwrap();
        let _ = writeln!(
            s,
            "{{\"car\": \"{car}\", \"case\": \"{case}\", \"hash\": \"{:016x}\", \"rows\": {rows}}}{end}",
            t.hash
        );
    }
    s += "]\n}\n";
    s
}

/// What differs between the recorded text and these traces, one line each.
fn differences(recorded: &str, all: &Traces, wheel: u64) -> Vec<String> {
    let v: Value = serde_json::from_str(recorded).expect("controls_parity.json");
    let mut out = Vec::new();
    if v["wheel_to_steer"].as_str() != Some(&format!("{wheel:016x}")) {
        out.push("wheel_to_steer's grid".to_string());
    }
    let empty = Vec::new();
    let old = v["cases"].as_array().unwrap_or(&empty);
    let is = |r: &Value, car: &str, case: &str| r["car"] == car && r["case"] == case;
    for (car, case, t) in all {
        let Some(r) = old.iter().find(|r| is(r, car, case)) else {
            out.push(format!("{car} | {case}: not recorded"));
            continue;
        };
        if r["hash"].as_str() == Some(&format!("{:016x}", t.hash)) {
            continue;
        }
        let new = t.rows();
        let row = |k: usize| -> Vec<f64> {
            let r = r["rows"][k].as_array().unwrap_or(&empty);
            r.iter().filter_map(Value::as_f64).collect()
        };
        let first = (0..new.len()).find(|&k| row(k) != new[k]);
        out.push(match first {
            Some(k) => format!(
                "{car} | {case}: at {} {:?}, recorded {:?}",
                SAMPLES
                    .get(k)
                    .map_or("the end".to_string(), |t| format!("tick {t}")),
                new[k],
                row(k)
            ),
            None => format!("{car} | {case}: the kept values agree to six decimals"),
        });
    }
    for r in old {
        let (car, case) = (&r["car"], &r["case"]);
        if !all.iter().any(|(a, b, _)| car == a && case == b) {
            out.push(format!("{car} | {case}: recorded, but no longer run"));
        }
    }
    out
}

/// The averages' file: one line per car and case.
fn values_text(all: &Traces) -> String {
    let mut s = String::new();
    for (car, case, t) in all {
        let (words, [a, b]) = t.near.kept();
        let _ = writeln!(s, "{words:016x} {a:?} {b:?} {car} | {case}");
    }
    s
}

/// `figures` with the full lock `n` of its last digits away.
fn lock_moved(figures: &Figures, n: i64) -> Figures {
    let bits = figures.full_lock_deg.to_bits() as i64 + n;
    Figures {
        full_lock_deg: f64::from_bits(bits as u64),
        ..*figures
    }
}

/// What is beyond the tolerance between the averages' file and these traces of `cars`, for the
/// full lock as it is and within `LOCK_DIGITS` of it.
fn beyond_tolerance(recorded: &str, all: &Traces, cars: &[(String, Figures)]) -> Vec<String> {
    let line = |l: &str| -> (Kept, String) {
        let v: Vec<&str> = l.splitn(4, ' ').collect();
        let n = |k: usize| v[k].parse::<f64>().unwrap();
        let words = u64::from_str_radix(v[0], 16).unwrap();
        ((words, [n(1), n(2)]), v[3].to_string())
    };
    let was: Vec<_> = recorded.lines().map(line).collect();
    if was.len() != all.len() {
        return vec![format!("{} traces, recorded {}", all.len(), was.len())];
    }
    let cases = cases();
    let near_the_lock = |i: usize, was: Kept| {
        let Some((_, figures)) = cars.get(i / cases.len()) else {
            return false;
        };
        let case = &cases[i % cases.len()];
        (-LOCK_DIGITS..=LOCK_DIGITS).any(|n| {
            let t = run_case(case, today(&lock_moved(figures, n)));
            differs(t.near.kept(), was, TOLERANCE).is_none()
        })
    };
    let of = |(i, ((car, case, t), (was, name))): (
        usize,
        (&(String, String, Trace), &(Kept, String)),
    )| {
        let here = format!("{car} | {case}");
        if here != *name {
            return Some(format!("{here}: recorded in its place: {name}"));
        }
        differs(t.near.kept(), *was, TOLERANCE)
            .filter(|_| !near_the_lock(i, *was))
            .map(|e| format!("{here}: {e}"))
    };
    all.iter().zip(&was).enumerate().filter_map(of).collect()
}

/// A lock a last digit away is another system's and passes; one a millionth away, or a
/// wheelbase a thousandth longer, is a change and does not.
#[test]
fn a_locks_last_digits_are_no_change() {
    let cars: Vec<_> = cars().into_iter().filter(|(k, _)| k == "gipippa").collect();
    let recorded = values_text(&traces(&cars, today));
    let moved = |f: &dyn Fn(&Figures) -> Figures| -> Vec<String> {
        let there: Vec<_> = cars.iter().map(|(k, c)| (k.clone(), f(c))).collect();
        beyond_tolerance(&recorded, &traces(&there, today), &there)
    };
    for n in [-3, -2, -1, 1, 2, 3] {
        assert_eq!(moved(&|f| lock_moved(f, n)), Vec::<String>::new(), "{n}");
    }
    let wider = moved(&|f| Figures {
        full_lock_deg: f.full_lock_deg * (1.0 + 1e-6),
        ..*f
    });
    assert!(wider.len() > 10, "{wider:?}");
    let longer = moved(&|f| Figures {
        wheelbase: f.wheelbase * 1.001,
        ..*f
    });
    assert!(!longer.is_empty());
}

/// To the last bit where it was recorded, within `TOLERANCE` on every system (a full lock some
/// last digits away counts as the same car: `LOCK_DIGITS`).
#[test]
fn todays_shaping_is_reproduced() {
    let (all, wheel) = everything();
    if std::env::var("M7_RECORD_CONTROLS_VALUES").is_ok_and(|v| v == "1") {
        assert!(EXACT_HERE && differences(RECORDED, &all, wheel).is_empty());
        std::fs::write(VALUES_FILE, values_text(&all)).unwrap();
        return;
    }
    if std::env::var("M7_RECORD_CONTROLS_PARITY").is_ok_and(|v| v == "1") {
        assert!(EXACT_HERE, "recorded on a macOS arm64 build only");
        std::fs::write(FILE, to_text(&all, wheel)).unwrap();
        std::fs::write(VALUES_FILE, values_text(&all)).unwrap();
        println!("recorded {} traces in {FILE}", all.len());
        for (car, figures) in cars() {
            println!("{car}: {figures:?}");
        }
        return;
    }
    let mut bad = beyond_tolerance(VALUES, &all, &cars());
    if EXACT_HERE {
        bad.extend(differences(RECORDED, &all, wheel));
    }
    let grid = format!("\"wheel_to_steer\": \"{wheel:016x}\"");
    assert!(RECORDED.contains(&grid), "wheel_to_steer's grid");
    assert!(
        bad.is_empty(),
        "{} of {} traces differ from the recorded ones:\n{}",
        bad.len(),
        all.len() + 1,
        bad.join("\n")
    );
}

/// `today` fills the controller's `CarSide` as `SimCar::shape_input` does: both shape the
/// same drive (real physics here, 2 s on each car with every device) to the same bits.
#[test]
fn the_sim_fills_the_cars_side_as_the_cases_do() {
    let mut sim = Sim::new();
    for kind in CarKind::ALL {
        sim.set_car(0, kind);
        let sc = &mut sim.cars[0];
        let mut step = today(&Figures {
            full_lock_deg: sc.car.info().full_lock_deg.abs(),
            wheel_turn_deg: kind.wheel_turn_deg(sc.car.params()),
            wheelbase: sc.car.params().wheelbase,
        });
        let driven = kind.traction_axle().wheels();
        for i in 0..2000 {
            let (hands, feet) = match i / 500 {
                0 | 2 => (Hands::Stick, Feet::Keys),
                1 => (Hands::Keys, Feet::Keys),
                _ => (Hands::Wheel, Feet::Pedals),
            };
            let steer = (i as f64 * 0.01).sin();
            let raw = raw_input(hands, feet, steer, 1.0, 0.0);
            let t = sc.car.telemetry();
            let w = &t.wheels;
            let profile = Profile {
                speed: t.speed,
                rear_slip: driven
                    .clone()
                    .map(|i| w[i].kappa)
                    .fold(f64::NEG_INFINITY, f64::max),
                rear_alpha: 0.5 * (w[2].alpha + w[3].alpha),
                front_alpha: 0.5 * (w[0].alpha + w[1].alpha),
                slip_rate: slip_rate_of(t.yaw_rate, t.lat_g, t.speed),
                aid: true,
                flick: true,
                reset: false,
            };
            let game = sc.shape_input(&raw, Aids::default());
            let here = step(&raw, &profile);
            let bits = |c: &Controls| {
                [c.steer, c.throttle, c.brake, c.clutch, c.handbrake].map(f64::to_bits)
            };
            assert_eq!(bits(&game), bits(&here), "{}, tick {i}", kind.key());
            sc.step(game);
        }
    }
}
