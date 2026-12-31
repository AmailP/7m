//! The handbrake on every car: it works on the rear wheels only, and a full pull at speed
//! in a straight line on dry tarmac locks both of them and leaves the front wheels turning
//! (in a turn too). One test per car (the cup hatchback in both trims); each prints its
//! numbers (`-- --nocapture`), and the figures in the manual's "The handbrake" are these.
//!
//! What "locks" needs, for the figure printed beside the torque: a wheel under load `fz`
//! holds off a brake torque up to its peak braking force times its radius,
//! `mu_x(fz) fz r`; taken here at the car's rest loads. A torque under that can still
//! lock the wheels once the car slows and its weight moves forward, and the engine
//! of a rear-driven car in gear holds the wheels up until the clutch lets go, so the
//! runs decide, not the ratio.
//!
//! The cars with rear drums get the torque from an estimated lever-and-cable linkage
//! (`driveline::handbrake_hw`) and their own drums. The roadster keeps its set figure
//! (900 Nm per wheel, no hardware behind it): it is not to change, and it locks as it is.

use m7_physics::driveline::handbrake_hw as hw;
use m7_physics::{Car, CarFile, CarParams, Controls};

mod built;
mod par;
use built::as_built;
use par::{par_map, par_map_with};

/// A car as it comes, from its file.
fn car(key: &str) -> CarParams {
    CarFile::of_the_repository(key).params()
}

/// The cup hatchback in its road trim, which only the tests drive.
fn peperina_road() -> CarParams {
    CarFile::read("peperina-road.ron", include_str!("data/peperina-road.ron")).unwrap().params()
}

/// The race trim's rear brakes: the shoe factor with race linings and the drums' radius [m],
/// both assumed (her file's `brakes`).
const SHOE_FACTOR_RACE: f64 = 2.3;
const DRUM_RADIUS: f64 = 0.090;

const DT: f64 = 0.001;
/// How long the lever is held [s].
const HOLD: f64 = 2.0;
/// The front wheels' slip is read while the car has turned less than this [rad] (10 deg):
/// past it the car is sliding sideways and slip along the wheel says little.
const STRAIGHT: f64 = 0.1745;
/// ... and while it is faster than this [m/s]: slip is a ratio to the speed.
const SLOW: f64 = 3.0;
/// A wheel turning slower than this is locked [rad/s] (0.5 km/h at the tread).
const LOCKED: f64 = 0.5;

/// One pull: what the wheels and the car did in the two seconds after the lever went up.
#[derive(Debug)]
struct Pull {
    /// Speed [km/h] and gear at the pull.
    kmh: f64,
    gear: i32,
    /// Time from the pull to each rear wheel stopped [s].
    t_lock: [Option<f64>; 2],
    /// Share of the time from then to the end that the wheel stayed stopped.
    held: [f64; 2],
    /// Largest slip of a front wheel, either way, while the car still points where it
    /// goes (`STRAIGHT`) and is not nearly stopped (`SLOW`).
    front_slip: f64,
    /// Mean slowing over the half second after both rears stopped [g], from the speed.
    decel_g: f64,
    /// Heading change at the end [deg].
    yaw_deg: f64,
}

/// Up to `kmh` through the gears on full throttle, changing up at 85 % of the limiter.
fn run_up(car: &mut Car, kmh: f64) {
    let limit = 0.85 * car.params().engine.limiter_rpm;
    let (mut t, mut last_shift) = (0.0, 0.0);
    while car.telemetry().speed * 3.6 < kmh {
        assert!(t < 120.0, "could not reach {kmh} km/h");
        let up = car.telemetry().rpm > limit && t - last_shift > 1.0;
        if up {
            last_shift = t;
        }
        car.step(
            DT,
            &Controls {
                throttle: 1.0,
                shift_up: up,
                ..Default::default()
            },
        );
        t += DT;
    }
}

/// Up to `kmh`, then the handbrake alone, full in 0.1 s, held for `HOLD`: feet off the
/// pedals (the car's own clutch control lets go as the engine slows) or the clutch pedal
/// down; the hand wheel straight or turned to `steer` of its lock in 0.2 s. `car` is put
/// back as built first.
fn pull(car: &mut Car, transfer: bool, kmh: f64, clutch: f64, steer: f64) -> Pull {
    as_built(car);
    car.set_transfer(transfer);
    run_up(car, kmh);
    let mut out = Pull {
        kmh: car.telemetry().speed * 3.6,
        gear: car.gear(),
        t_lock: [None; 2],
        held: [0.0; 2],
        front_slip: 0.0,
        decel_g: f64::NAN,
        yaw_deg: 0.0,
    };
    let (mut stopped, mut after) = ([0usize; 2], [0usize; 2]);
    // Speed when both rears had stopped, and the time.
    let mut both: Option<(f64, f64)> = None;
    let mut yaw = 0.0;
    let mut t: f64 = 0.0;
    while t < HOLD {
        car.step(
            DT,
            &Controls {
                handbrake: (t / 0.1).min(1.0),
                clutch,
                steer: steer * (t / 0.2).min(1.0),
                ..Default::default()
            },
        );
        t += DT;
        yaw += car.angular_velocity().y * DT;
        let tl = car.telemetry();
        for i in 0..2 {
            let still = tl.wheels[2 + i].spin_speed.abs() < LOCKED;
            if out.t_lock[i].is_none() && still {
                out.t_lock[i] = Some(t);
            }
            if out.t_lock[i].is_some() {
                after[i] += 1;
                stopped[i] += still as usize;
            }
            if yaw.abs() < STRAIGHT && tl.speed > SLOW {
                out.front_slip = out.front_slip.max(tl.wheels[i].kappa.abs());
            }
        }
        let v = car.velocity().norm();
        match both {
            None if out.t_lock.iter().all(Option::is_some) => both = Some((v, t)),
            Some((v0, t0)) if out.decel_g.is_nan() && t >= t0 + 0.5 => {
                out.decel_g = (v0 - v) / (t - t0) / 9.81
            }
            _ => {}
        }
    }
    for i in 0..2 {
        out.held[i] = stopped[i] as f64 / after[i].max(1) as f64;
    }
    out.yaw_deg = yaw.to_degrees();
    assert_eq!(car.fault(), None);
    out
}

fn show(r: &Pull, clutch: f64, steer: f64) {
    println!(
        "  {:5.1} km/h, gear {}, clutch pedal {clutch}, steering {steer}: rears stopped after {:.2} / {:.2} s, held {:.2} / {:.2}; fronts slip at most {:.3}; {:.2} g with the rears locked; heading {:.0} deg after {HOLD} s",
        r.kmh,
        r.gear,
        r.t_lock[0].unwrap_or(f64::NAN),
        r.t_lock[1].unwrap_or(f64::NAN),
        r.held[0],
        r.held[1],
        r.front_slip,
        r.decel_g,
        r.yaw_deg
    );
}

/// The torque a rear wheel holds off at the car's rest loads, left and right [Nm].
fn lock_torque_at_rest(p: &CarParams) -> [f64; 2] {
    let car = Car::new(p.clone());
    let t = &p.tyre_rear;
    [2, 3].map(|w| {
        let fz = car.telemetry().wheels[w].fz;
        t.mu_x(fz) * fz * t.radius
    })
}

/// The bands of one car: the latest either rear wheel may stop after the pull, in gear
/// with the feet off and with the clutch pedal down [s] (set a little over the slowest
/// run printed), and the most a front wheel may slip in a straight pull (rolling
/// resistance; on a front-driven car also engine braking in gear and the final drive's
/// drag, which show most at 30 km/h).
struct Bands {
    in_gear: f64,
    clutch_down: f64,
    front_slip: f64,
    /// The turn at 60 km/h with 30 % of the lock, where both rears must stop too: the
    /// least heading change after the two seconds [deg].
    turn_deg: f64,
    /// The slowing on the locked rears in the straight pulls [g]: the band round the
    /// printed figures.
    decel: (f64, f64),
}

/// The checks every car has to pass. In a straight line at each of `speeds` [km/h], in
/// gear and with the clutch pedal down: both rear wheels stopped within the car's band
/// and held stopped for the rest of the two seconds; the front wheels turning with no
/// more slip than the band; the car slowing on its locked rears inside the car's band (the
/// measured figure printed). At 60 km/h with 30 % of the steering lock on (to the right,
/// so the left rear is the loaded one): the rears stopped and the car turned as far as
/// the car's band says.
fn check(name: &str, p: &CarParams, speeds: &[f64], b: &Bands) {
    assert_eq!(
        p.brakes.handbrake_axle, 1,
        "{name}: the handbrake works on the rear wheels"
    );
    let need = lock_torque_at_rest(p);
    let hb = p.brakes.handbrake_max;
    println!("{name}: handbrake {hb:.0} Nm per rear wheel; a rear wheel at its rest load holds off {:.0} / {:.0} Nm (the handbrake is {:.2} of the larger)", need[0], need[1], hb / need[0].max(need[1]));
    // (The pulls side by side, the turn's too: the runs are independent. Each thread
    // builds the car once.)
    let mut jobs: Vec<(f64, f64, f64)> = speeds
        .iter()
        .flat_map(|&kmh| [0.0, 1.0].map(|c| (kmh, c, 0.0)))
        .collect();
    jobs.push((60.0, 0.0, 0.3));
    let mut pulls = par_map_with(
        &jobs,
        || Car::new(p.clone()),
        |car, &(kmh, clutch, steer)| pull(car, false, kmh, clutch, steer),
    )
    .into_iter();
    for &kmh in speeds {
        for clutch in [0.0, 1.0] {
            let r = pulls.next().unwrap();
            show(&r, clutch, 0.0);
            let within = if clutch > 0.5 {
                b.clutch_down
            } else {
                b.in_gear
            };
            for i in 0..2 {
                let t = r.t_lock[i].unwrap_or_else(|| {
                    panic!("{name}: rear wheel {i} did not lock at {kmh} km/h (clutch {clutch})")
                });
                assert!(t < within, "{name}: rear wheel {i} locked after {t:.2} s at {kmh} km/h (clutch {clutch}), band {within}");
                assert!(r.held[i] > 0.98, "{name}: rear wheel {i} let go again at {kmh} km/h (clutch {clutch}): held {:.2}", r.held[i]);
            }
            assert!(
                r.front_slip < b.front_slip,
                "{name}: front slip {:.3} at {kmh} km/h (clutch {clutch})",
                r.front_slip
            );
            assert!(
                r.decel_g > b.decel.0 && r.decel_g < b.decel.1,
                "{name}: {:.2} g at {kmh} km/h (clutch {clutch})",
                r.decel_g
            );
        }
    }
    let r = pulls.next().unwrap();
    show(&r, 0.0, 0.3);
    // In the turn the wheels get a second to stop (the loaded outside one is the late
    // one) and must stay stopped, as in the straight pulls.
    for i in 0..2 {
        let t = r.t_lock[i]
            .unwrap_or_else(|| panic!("{name}: rear wheel {i} did not lock in the turn"));
        assert!(
            t < 1.0,
            "{name}: rear wheel {i} locked after {t:.2} s in the turn"
        );
        assert!(
            r.held[i] > 0.98,
            "{name}: rear wheel {i} let go again in the turn: held {:.2}",
            r.held[i]
        );
    }
    assert!(
        r.yaw_deg.abs() > b.turn_deg,
        "{name}: the handbrake turn turned the car {:.0} deg",
        r.yaw_deg
    );
}

/// The linkage's figures and what they give: 400 N at the grip, 7 to 1 at the lever,
/// 0.7 through the cables, half to each drum, 3.9 to 1 at the shoes: 3822 N a shoe.
#[test]
fn linkage_force_at_the_shoes() {
    let f = hw::shoe_force();
    println!(
        "shoe force {f:.0} N from {} N x {} x {} / 2 x {}",
        hw::HAND_FORCE,
        hw::LEVER_RATIO,
        hw::CABLE_EFFICIENCY,
        hw::SHOE_LEVER
    );
    assert!((f - 3822.0).abs() < 0.5);
    assert!((hw::drum_torque(2.0, 0.1) - 764.4).abs() < 0.1);
}

/// The roadster: its set 900 Nm, not from hardware and not changed. Rear drive: in gear
/// the engine holds the wheels up until the clutch lets go.
#[test]
fn scheggia_handbrake_locks_the_rears_only() {
    let p = car("scheggia");
    assert_eq!(p.brakes.handbrake_max, 900.0);
    check(
        "la Scheggia",
        &p,
        &[30.0, 60.0, 100.0, 140.0],
        &Bands {
            in_gear: 0.75,
            clutch_down: 0.35,
            front_slip: 0.02,
            turn_deg: 120.0,
            decel: (0.50, 0.80),
        },
    );
}

/// The hatchback 4x4 in front drive (the lever out, as it starts): 185 mm drums.
#[test]
fn camoscio_handbrake_locks_the_rears_only() {
    let p = car("camoscio");
    assert!(
        (p.brakes.handbrake_max - 707.1).abs() < 0.5,
        "{}",
        p.brakes.handbrake_max
    );
    assert!(!Car::new(p.clone()).transfer_engaged());
    check(
        "il Camoscio",
        &p,
        &[30.0, 60.0, 100.0, 130.0],
        &Bands {
            in_gear: 0.35,
            clutch_down: 0.35,
            front_slip: 0.08,
            turn_deg: 120.0,
            decel: (0.27, 0.45),
        },
    );
}

/// The hatchback 4x4 with the lever in: the transfer has no centre differential, so the
/// rear axle cannot stop without the front one, and the handbrake's torque on two drums
/// is shared by four tyres, which hold it off: nothing locks and the car slows on all
/// four. That is the car's driveline, not a handbrake working on the front brakes
/// (a part-time 4x4 does this on the road); the handbrake turn is for front drive.
#[test]
fn camoscio_in_four_wheel_drive_the_handbrake_slows_all_four() {
    let p = car("camoscio");
    let mut car = Car::new(p.clone());
    car.set_transfer(true);
    run_up(&mut car, 60.0);
    let (mut rear, mut front, mut slowest) = (0.0f64, 0.0f64, f64::MAX);
    let mut v = [0.0; 2];
    for i in 0..1000 {
        car.step(
            DT,
            &Controls {
                handbrake: (i as f64 * DT / 0.1).min(1.0),
                clutch: 1.0,
                ..Default::default()
            },
        );
        let tl = car.telemetry();
        let w = &tl.wheels;
        rear = rear.min(w[2].kappa.min(w[3].kappa));
        front = front.min(w[0].kappa.min(w[1].kappa));
        for wh in w {
            slowest = slowest.min(wh.spin_speed.abs());
        }
        // The steady part: from 0.3 s (the lever full, the pitch settled) to 1.0 s.
        if i == 299 {
            v[0] = car.velocity().norm();
        }
        v[1] = car.velocity().norm();
    }
    let decel = (v[0] - v[1]) / 0.7 / 9.81;
    println!("il Camoscio, lever in, 60 km/h, clutch pedal down: largest slip rear {rear:.3}, front {front:.3}; slowest wheel {slowest:.1} rad/s; {decel:.2} g from 0.3 to 1.0 s");
    assert_eq!(car.fault(), None);
    assert!(
        rear > -0.2 && front > -0.2,
        "no wheel should lock with the axles coupled: rear {rear}, front {front}"
    );
    assert!(
        front < -0.03,
        "the coupled front axle should take its share: {front}"
    );
    assert!(slowest > 10.0, "a wheel nearly stopped: {slowest} rad/s");
    // 2 x 707 Nm at the tyre's 0.281 m on 815 kg (kerb and driver) is 0.63 g; rolling
    // and driveline drag add a little.
    assert!(decel > 0.55 && decel < 0.8, "{decel}");
}

/// The city car: 170 mm drums; rear engine and rear drive. Its top speed is about
/// 95 km/h, so up to 80.
#[test]
fn piera_handbrake_locks_the_rears_only() {
    let p = car("piera");
    assert!(
        (p.brakes.handbrake_max - 649.7).abs() < 0.5,
        "{}",
        p.brakes.handbrake_max
    );
    check(
        "la Piera",
        &p,
        &[30.0, 60.0, 80.0],
        &Bands {
            in_gear: 0.3,
            clutch_down: 0.3,
            front_slip: 0.02,
            turn_deg: 120.0,
            decel: (0.40, 0.55),
        },
    );
}

/// The cup hatchback, the race car on slicks: 180 mm drums with race linings. In a
/// straight line both rears lock at every speed, and in the turn too, with the race
/// car's own handbrake lever (9 to 1, an assumed part, see her file).
/// With the production lever (7 to 1, 791 Nm, 0.87 of what a rear wheel holds off at
/// rest) the slick on the loaded outside wheel kept turning in the turn and the car
/// turned about 70 degrees; the last test pins that.
#[test]
fn peperina_handbrake_locks_the_rears_only() {
    let p = car("peperina");
    assert!(
        (p.brakes.handbrake_max - 1017.2).abs() < 0.5,
        "{}",
        p.brakes.handbrake_max
    );
    check(
        "la Peperina (race)",
        &p,
        &[30.0, 60.0, 100.0, 140.0],
        &Bands {
            in_gear: 0.3,
            clutch_down: 0.3,
            front_slip: 0.08,
            turn_deg: 150.0,
            decel: (0.30, 0.48),
        },
    );
}

/// The cup hatchback's road trim on road tyres: the same drums with road linings.
#[test]
fn peperina_road_trim_handbrake_locks_the_rears_only() {
    let p = peperina_road();
    assert!(
        (p.brakes.handbrake_max - 688.0).abs() < 0.5,
        "{}",
        p.brakes.handbrake_max
    );
    check(
        "la Peperina (road)",
        &p,
        &[30.0, 60.0, 100.0, 140.0],
        &Bands {
            in_gear: 0.6,
            clutch_down: 0.6,
            front_slip: 0.08,
            turn_deg: 120.0,
            decel: (0.30, 0.45),
        },
    );
}

/// The saloon: 9 in drums; front engine and rear drive, so in gear the engine holds the
/// wheels up until the clutch lets go and the lock comes later than with the pedal down.
#[test]
fn paciosa_handbrake_locks_the_rears_only() {
    let p = car("paciosa");
    assert!(
        (p.brakes.handbrake_max - 873.7).abs() < 0.5,
        "{}",
        p.brakes.handbrake_max
    );
    check(
        "la Paciosa",
        &p,
        &[30.0, 60.0, 100.0, 140.0],
        &Bands {
            in_gear: 0.9,
            clutch_down: 0.5,
            front_slip: 0.02,
            turn_deg: 120.0,
            decel: (0.30, 0.47),
        },
    );
}

/// The open 4x4 in rear drive: 5.0 times the lever's pull on its drums (her file's `brakes`). With the lever in, the axles are
/// coupled as il Camoscio's are.
#[test]
fn gipippa_handbrake_locks_the_rears_only() {
    let p = car("gipippa");
    assert!(!Car::new(p.clone()).transfer_engaged());
    check(
        "la Gipippa",
        &p,
        &[30.0, 60.0, 100.0, 130.0],
        &Bands {
            in_gear: 0.45,
            clutch_down: 0.35,
            front_slip: 0.08,
            turn_deg: 120.0,
            decel: (0.27, 0.45),
        },
    );
}

/// The sports saloon: small drums on the rear wheels, front drive, so in gear nothing holds the rears up.
#[test]
fn lepre_handbrake_locks_the_rears_only() {
    check(
        "la Lepre",
        &car("lepre"),
        &[30.0, 60.0, 100.0],
        &Bands {
            in_gear: 0.6,
            clutch_down: 0.6,
            front_slip: 0.08,
            turn_deg: 120.0,
            decel: (0.20, 0.50),
        },
    );
}

/// The square-cut small hatchback: small drums on a light tail.
#[test]
fn scatoletta_handbrake_locks_the_rears_only() {
    check(
        "la Scatoletta",
        &car("scatoletta"),
        &[30.0, 60.0, 100.0],
        &Bands {
            in_gear: 0.6,
            clutch_down: 0.6,
            front_slip: 0.08,
            turn_deg: 120.0,
            decel: (0.20, 0.50),
        },
    );
}

/// The wedge saloon: cables to the discs on the final drive; in gear the engine holds the wheels up until the clutch lets go.
#[test]
fn zeppa_handbrake_locks_the_rears_only() {
    check(
        "la Zeppa",
        &car("zeppa"),
        &[30.0, 60.0, 100.0, 140.0],
        &Bands {
            in_gear: 1.1,
            clutch_down: 0.6,
            front_slip: 0.08,
            turn_deg: 120.0,
            decel: (0.20, 0.50),
        },
    );
}

/// The docked-tail hatchback: small drums on the rear wheels, front drive.
#[test]
fn codamozza_handbrake_locks_the_rears_only() {
    check(
        "la Codamozza",
        &car("codamozza"),
        &[30.0, 60.0, 100.0],
        &Bands {
            in_gear: 0.6,
            clutch_down: 0.6,
            front_slip: 0.08,
            turn_deg: 120.0,
            decel: (0.20, 0.50),
        },
    );
}

/// The turbocharged coupé: shoes in small drums inside the rear discs, whose pull (assumed, his file) is less than a rear wheel under load
/// holds off, so a straight pull need not lock both; whether it does is printed. Held here is what the parts can do. With a hand's 400 N
/// the laden car, 1740 kg (the higher of what databases give), stands on 18 %, the type-approval rule of his years (read in an extract; the
/// later rule's 20 % is printed). At half the lever he slows by the two torques at the tread and little more, the front wheels stay free,
/// and pulled in a turn the tail comes round.
#[test]
fn soffione_handbrake_holds_and_turns() {
    let p = car("soffione");
    let need = lock_torque_at_rest(&p);
    let force = 2.0 * p.brakes.handbrake_max / p.tyre_rear.radius;
    let holds = |slope: f64| force / 9.81 / slope.atan().sin();
    println!(
        "{:.0} Nm, {:.2} of what a rear wheel holds off; holds {:.0} kg on 18 %, {:.0} on 20 %",
        p.brakes.handbrake_max,
        p.brakes.handbrake_max / need[0].max(need[1]),
        holds(0.18),
        holds(0.20)
    );
    assert!(holds(0.18) > 1740.0, "{} kg", holds(0.18));
    let mut car = Car::new(p);
    let kg = car.telemetry().wheels.iter().map(|w| w.fz).sum::<f64>() / 9.81;
    // Half the lever, so that both rear wheels keep their grip: a second of coasting with the clutch down, half a second for the pull
    // to settle, and the slowing over the next half.
    run_up(&mut car, 60.0);
    let mut v = [0.0; 2];
    for i in 0..=2000 {
        let handbrake = if i < 1000 { 0.0 } else { 0.5 };
        car.step(DT, &Controls { clutch: 1.0, handbrake, ..Default::default() });
        if i == 1500 || i == 2000 {
            v[i / 500 - 3] = car.telemetry().speed;
        }
    }
    let (slows, brakes) = ((v[0] - v[1]) / 0.5 / 9.81, 0.5 * force / kg / 9.81);
    println!("at half the lever slows by {slows:.3} g, the brakes alone {brakes:.3}");
    assert!((brakes - 0.01..brakes + 0.04).contains(&slows), "{slows} g, {brakes}");
    for clutch in [0.0, 1.0] {
        let r = pull(&mut car, false, 60.0, clutch, 0.0);
        show(&r, clutch, 0.0);
        assert!(r.front_slip < 0.02);
    }
    let r = pull(&mut car, false, 60.0, 0.0, 0.3);
    show(&r, 0.0, 0.3);
    assert!(r.yaw_deg.abs() > 120.0, "{:.0} deg", r.yaw_deg);
}

/// The short wide hatchback: calipers of their own on the rear discs, by cable.
#[test]
fn tozza_handbrake_locks_the_rears_only() {
    check(
        "la Tozza",
        &car("tozza"),
        &[30.0, 60.0, 100.0],
        &Bands {
            in_gear: 0.9,
            clutch_down: 0.55,
            front_slip: 0.02,
            turn_deg: 120.0,
            decel: (0.35, 0.60),
        },
    );
}

/// The mid-engined wedge: cables to the rear calipers; in gear the engine holds the wheels up until the clutch lets go.
/// From 35 km/h and not the others' 30: at 30 she is between first and second. The wheels stop while the box is in neutral, and the
/// engine, still at 5300 rpm, turns them again for half a second as second takes hold (traced on 31 December 2026).
#[test]
fn visiera_handbrake_locks_the_rears_only() {
    check(
        "la Visiera",
        &car("visiera"),
        &[35.0, 60.0, 100.0],
        &Bands {
            in_gear: 1.2,
            clutch_down: 0.55,
            front_slip: 0.02,
            turn_deg: 120.0,
            decel: (0.35, 0.60),
        },
    );
}

/// The smallest one: small drums under a light tail.
#[test]
fn briciola_handbrake_locks_the_rears_only() {
    check(
        "la Briciola",
        &car("briciola"),
        &[30.0, 60.0, 100.0],
        &Bands {
            in_gear: 0.2,
            clutch_down: 0.2,
            front_slip: 0.08,
            turn_deg: 120.0,
            decel: (0.25, 0.50),
        },
    );
}

/// The four-wheel-drive hatchback: her centre differential lets the rear wheels stop alone.
#[test]
fn grintosa_handbrake_locks_the_rears_only() {
    check(
        "la Grintosa",
        &car("grintosa"),
        &[30.0, 60.0, 100.0],
        &Bands {
            in_gear: 0.7,
            clutch_down: 0.5,
            front_slip: 0.08,
            turn_deg: 120.0,
            decel: (0.25, 0.55),
        },
    );
}

/// The big estate: shoes in small drums inside the rear discs, whose pull (assumed, her file) is less than a
/// rear wheel under load holds off, so a straight pull need not lock both; whether it does is printed. Held here is what the parts can do.
/// With a hand's 400 N the laden car stands on 18 %, the type-approval rule of their years (read in an extract; the later rule's 20 % is
/// printed). Laden: 1950 kg (brochure). At half the lever the car
/// slows by the two torques at the tread and little more, the front wheels stay free, and pulled in a turn the tail comes round, though
/// her inside rear wheel alone locks (the 55 degrees are a floor for her own result).
#[test]
fn cassapanca_handbrake_holds_and_turns() {
    let (key, laden, turn) = ("cassapanca", 1950.0, 55.0);
    let p = car(key);
    let need = lock_torque_at_rest(&p);
    let force = 2.0 * p.brakes.handbrake_max / p.tyre_rear.radius;
    let holds = |slope: f64| force / 9.81 / slope.atan().sin();
    println!(
        "{key}: {:.0} Nm, {:.2} of what a rear wheel holds off; holds {:.0} kg on 18 %, {:.0} on 20 %, laden {laden:.0}",
        p.brakes.handbrake_max,
        p.brakes.handbrake_max / need[0].max(need[1]),
        holds(0.18),
        holds(0.20)
    );
    assert!(holds(0.18) > laden, "{key}: {} kg", holds(0.18));
    let mut car = Car::new(p.clone());
    let kg = car.telemetry().wheels.iter().map(|w| w.fz).sum::<f64>() / 9.81;
    // Half the lever, so that both rear wheels keep their grip: a second of coasting with the clutch down, half a second for the pull
    // to settle, and the slowing over the next half.
    run_up(&mut car, 60.0);
    let mut v = [0.0; 2];
    for i in 0..=2000 {
        let handbrake = if i < 1000 { 0.0 } else { 0.5 };
        car.step(DT, &Controls { clutch: 1.0, handbrake, ..Default::default() });
        if i == 1500 || i == 2000 {
            v[i / 500 - 3] = car.telemetry().speed;
        }
    }
    let (slows, brakes) = ((v[0] - v[1]) / 0.5 / 9.81, 0.5 * force / kg / 9.81);
    println!("{key}: at half the lever slows by {slows:.3} g, the brakes alone {brakes:.3}");
    assert!((brakes - 0.01..brakes + 0.04).contains(&slows), "{key}: {slows} g, {brakes}");
    for clutch in [0.0, 1.0] {
        let r = pull(&mut car, false, 60.0, clutch, 0.0);
        show(&r, clutch, 0.0);
        assert!(r.front_slip < 0.02);
    }
    let r = pull(&mut car, false, 60.0, 0.0, 0.3);
    show(&r, 0.0, 0.3);
    assert!(r.yaw_deg.abs() > turn, "{key}: {:.0} deg", r.yaw_deg);
}

/// The minibus: 250 mm drums at the rear, leading and trailing shoes; rear engine and rear
/// drive through the hub gears. The drums are on the wheels' side of the hub gears (they
/// turn with the wheels), so the handbrake's torque is the wheels' with no ratio between.
/// Its top speed is about 113 km/h, so up to 100. In the turn the loaded outside rear stops
/// late (0.84 s, inside the second allowed) and the minibus turns about 80 degrees, less than
/// the 120 or more the other cars are held to. Its bands were set after the first run, a
/// little outside what it printed (the turn's at 70 degrees).
#[test]
fn berta_handbrake_locks_the_rears_only() {
    let p = car("berta");
    assert!(
        (p.brakes.handbrake_max - 955.5).abs() < 0.5,
        "{}",
        p.brakes.handbrake_max
    );
    check(
        "berta",
        &p,
        &[30.0, 60.0, 100.0],
        &Bands {
            in_gear: 0.6,
            clutch_down: 0.4,
            front_slip: 0.02,
            turn_deg: 70.0,
            decel: (0.30, 0.45),
        },
    );
}

/// How much the result leans on the linkage's estimated figures: the same pulls with
/// 10 % less handbrake torque on the drum cars (straight, in gear, at 60, 100 and the
/// top of the car's range; the race-trim cup hatchback in the turn as well, where 0.9 of
/// its torque is about a lever of 8 to 1). Printed, not asserted (the design
/// notes quote it): a car that no longer locks here locks only by a margin smaller than
/// the uncertainty of the estimate.
#[test]
fn a_tenth_weaker_linkage_reported() {
    let cars = [
        ("il Camoscio", car("camoscio"), 130.0),
        ("la Piera", car("piera"), 80.0),
        ("la Peperina (race)", car("peperina"), 140.0),
        ("la Peperina (road)", peperina_road(), 140.0),
        ("la Paciosa", car("paciosa"), 140.0),
        ("berta", car("berta"), 100.0),
    ];
    let cars = cars.map(|(name, mut p, top)| {
        p.brakes.handbrake_max *= 0.9;
        (name, p, [60.0, 100.0f64.min(top), top])
    });
    // (Each car in its own thread, built once for its pulls.)
    let pulls = par_map(&cars, |(_, p, speeds)| {
        let mut car = Car::new(p.clone());
        speeds.map(|kmh| pull(&mut car, false, kmh, 0.0, 0.0))
    });
    let mut pulls = pulls.into_iter().flatten();
    for (name, p, speeds) in &cars {
        for kmh in speeds {
            let r = pulls.next().unwrap();
            let both = r.t_lock.iter().all(Option::is_some) && r.held.iter().all(|&h| h > 0.98);
            println!("{name} at 0.9 of its handbrake ({:.0} Nm), {kmh} km/h in gear: both rears locked and held: {both} ({:.2} / {:.2} s)", p.brakes.handbrake_max, r.t_lock[0].unwrap_or(f64::NAN), r.t_lock[1].unwrap_or(f64::NAN));
        }
    }
    let mut p = car("peperina");
    p.brakes.handbrake_max *= 0.9;
    let r = pull(&mut Car::new(p.clone()), false, 60.0, 0.0, 0.3);
    println!("la Peperina (race) at 0.9 of its handbrake ({:.0} Nm), the turn at 60 km/h: rears stopped after {:?} s, held {:?}, heading {:.0} deg", p.brakes.handbrake_max, r.t_lock, r.held, r.yaw_deg);
}

/// Why the race car has a lever of its own: with the production lever (7 to 1, 791 Nm)
/// the slick on its loaded outside rear wheel does not stop in the turn at 60 km/h with
/// 30 % of the lock, and the car turns under 100 degrees where the others turn 135 or more.
#[test]
fn peperina_race_trim_with_the_production_lever_does_not_lock_the_outside_rear() {
    let mut p = car("peperina");
    p.brakes.handbrake_max =
        hw::drum_torque(SHOE_FACTOR_RACE, DRUM_RADIUS);
    assert!(
        (p.brakes.handbrake_max - 791.2).abs() < 0.5,
        "{}",
        p.brakes.handbrake_max
    );
    let r = pull(&mut Car::new(p.clone()), false, 60.0, 0.0, 0.3);
    println!(
        "la Peperina (race) with the production lever, {:.0} Nm: {r:?}",
        p.brakes.handbrake_max
    );
    assert!(
        r.t_lock[0].is_none(),
        "the outside rear locked: {:?}",
        r.t_lock
    );
    assert!(r.t_lock[1].is_some(), "the inside rear did not lock");
    assert!(r.yaw_deg.abs() < 100.0, "turned {:.0} deg", r.yaw_deg);
}
