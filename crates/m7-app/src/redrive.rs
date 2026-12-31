//! `--replay`: a recording's inputs driven again without a picture, to see what a drive does after a
//! change. (The replay a player sees, which shows the recorded car, is `replay`.)

use crate::controls::shaping::RawInput;
use crate::sim::{self, Sim};
use crate::{incidents, last_drive, scene};

/// `--replay FILE`: drives the recording's inputs again in `sim` and prints how far the tail got out
/// and where the car ended.
pub fn run(path: &str, sim: Sim, aids: bool) {
    let text = std::fs::read_to_string(path).expect("cannot read recording");
    let r = replayed(&text, sim, aids).unwrap_or_else(|e| {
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
fn replayed(text: &str, mut sim: Sim, aids: bool) -> Result<Replayed, String> {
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
    let (mut started, mut t_sim, mut gear, mut refusals) = (None, 0.0f64, 1i32, 0);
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
        // (Reverse asked for and refused, `reverse_meshes`: the box is in neutral, and the press comes again.)
        let count = sim.cars[0].car.gearbox().refusals;
        if gear < 0 && count > refusals {
            gear = 0;
        }
        refusals = count;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recorder::{csv_header, recorded};
    use crate::{cars, transfer_lever};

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
            let r = replayed(&text, Sim::new(), false).unwrap();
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
        let apart = replayed(&text, Sim::new(), false).unwrap().apart.unwrap();
        // (Without the lever's column, as a recording of before it.)
        let cut = |l: &str| l.rsplit_once(',').unwrap().0.to_string();
        let without: String = text.lines().map(|l| cut(l) + "\n").collect();
        let out = replayed(&without, Sim::new(), false).unwrap().apart.unwrap();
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
                let apart = replayed(&text, Sim::new(), false).unwrap().apart.unwrap();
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
        let apart = replayed(&text, Sim::new(), false).unwrap().apart.unwrap();
        assert!(apart < 0.2, "{apart}");
    }
}
