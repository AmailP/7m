//! The drive recorder: a row a frame of what the driver did and what the car did, in a file that
//! `--where` (`incidents`), `--replay` (`redrive`) and a note's last minute (`last_drive`) read.

use crate::controls::shaping::RawInput;
use crate::sim::{self, Sim};
use crate::{incidents, last_drive, paths};
use bevy::prelude::Resource;

/// Drive recorder state: `telemetry.csv` in the per-user data folder, overwritten on
/// every launch; the position columns (`incidents::HEADER`) are appended at the end so
/// readers of the older columns keep working. One row per rendered frame while anything is happening; while the car stands
/// still with no pedal or steering input only a heartbeat row every
/// [`IDLE_HEARTBEAT_S`] is kept (and the last idle row before activity resumes, so a
/// replay holds the idle input until then).
#[derive(Resource, Default)]
pub struct Recorder {
    out: Option<std::io::BufWriter<std::fs::File>>,
    /// Sim time and raw steering of the last row written.
    last_t: Option<f64>,
    last_steer: f64,
    /// Wall time and tick count of the last physics advance (the frame the next row
    /// describes).
    pub phys_ms: f64,
    pub phys_ticks: u32,
    /// Most recent idle row not written.
    pending: Option<(f64, String)>,
    /// The rows of the last minute, for a note.
    kept: last_drive::Kept,
}

impl Recorder {
    /// The last minute driven as a recording, and how long it is [s] (`None`: nothing driven).
    pub fn last_minute(&self) -> Option<(String, f64)> {
        Some((self.kept.text(&csv_header())?, self.kept.seconds()))
    }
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

/// Frame cost columns, appended after the position's: the frame's wall time, and the wall time and tick
/// count of the physics advance in it (empty in rows built without a frame).
const FRAME_COST_HEADER: &str = "frame_ms,phys_ms,phys_ticks";

/// The recorder's header line (the position columns, the frame cost and the pose are appended
/// after the first ones, each after those before it).
pub fn csv_header() -> String {
    format!(
        "t,raw_steer,raw_thr,raw_brk,raw_hb,analog,steer,thr,brk,hb,gear,rpm,speed_kmh,vx,vz,yaw_rate,\
         long_g,lat_g,thr_actual,eng_torque,clutch_slip,clutch_torque,rack,\
         fz_fl,fz_fr,fz_rl,fz_rr,k_fl,k_fr,k_rl,k_rr,a_fl,a_fr,a_rl,a_rr,s_fl,s_fr,s_rl,s_rr,\
         fx_rl,fx_rr,fy_fl,fy_fr,fy_rl,fy_rr,w_rl,w_rr,{},{FRAME_COST_HEADER},{}",
        incidents::HEADER,
        last_drive::HEADER
    )
}

/// One recorder row for the current state.
pub fn csv_row(sim: &Sim, raw: &RawInput) -> String {
    use std::fmt::Write as _;
    let t = sim.cars[0].car.telemetry();
    let time = sim.ticks as f64 * sim::DT;
    let wh = &t.wheels;
    let c = &sim.cars[0].controls;
    // Velocity of the sprung CG in chassis axes (x forward, z right).
    let v = sim.cars[0].car.chassis_pose().rotation.inverse() * sim.cars[0].car.velocity();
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
    let p = sim.cars[0].car.cg_position();
    let _ = write!(
        row,
        ",{}",
        incidents::fields(
            [p.x, p.y, p.z],
            sim.scene,
            sim.road_position(0),
            sim.cars[0].stats.frame_peak,
            sim.cars[0].kind
        )
    );
    row
}

/// The whole row, the frame's cost and the car's pose with it.
pub fn recorded(sim: &Sim, raw: &RawInput, cost: [f64; 3]) -> String {
    let (row, pose) = (csv_row(sim, raw), last_drive::fields(sim));
    format!("{row},{:.2},{:.2},{:.0},{pose}", cost[0], cost[1], cost[2])
}

/// The row of a frame, written to the file (made at the first) unless the car stands idle.
pub fn record_row(rec: &mut Recorder, sim: &Sim, raw: &RawInput, cost: [f64; 3]) {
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
    let t = sim.cars[0].car.telemetry();
    let time = sim.ticks as f64 * sim::DT;
    let spin = t
        .wheels
        .iter()
        .map(|w| w.spin_speed.abs())
        .fold(0.0, f64::max);
    let idle = recorder_idle(
        sim.cars[0].car.velocity().norm(),
        t.yaw_rate,
        spin,
        raw,
        rec.last_steer,
    );
    // (Nor while the car waits for the ground of the place it is put in: it has the old place's
    // metres still.)
    if rec.last_t == Some(time) || sim.world_place.is_some() {
        return;
    }
    let row = recorded(sim, raw, cost);
    if !recorder_keep(idle, time, rec.last_t) {
        rec.pending = Some((time, row));
        return;
    }
    let Some(w) = rec.out.as_mut() else { return };
    if !idle {
        if let Some((t, p)) = rec.pending.take() {
            let _ = writeln!(w, "{p}");
            rec.kept.push(t, &p);
        }
    }
    rec.pending = None;
    let _ = writeln!(w, "{row}");
    rec.kept.push(time, &row);
    rec.last_t = Some(time);
    rec.last_steer = raw.steer;
    if sim.ticks % 500 < 10 {
        let _ = w.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lot_brick, made, road_bricks_tests, scene, world_folders};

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

    /// The whole path on a road of a world: drive off it into whatever is there, write the
    /// recorder's CSV, find the excursion with `--where`'s code.
    #[test]
    fn road_off_road_found_in_the_recording() {
        let mut sim = road_bricks_tests::in_world(world_folders::country(), None);
        // (where the ground beside the road is level, on the right of the way east)
        let m = made::middle(made::cell());
        sim.teleport(0, [m[0] - 450.0, m[1] + 1.75], 0.0);
        lot_brick::settle(&mut sim);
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
        assert_eq!(rec.scene, Ok(Some(scene::SceneId::World)));
        assert!(rec.rows.iter().all(|r| r.road.is_some() && r.s.is_finite()));
        // From the right-hand lane over the edge.
        let roads = sim.roads().unwrap();
        let off = incidents::excursions(&rec.rows, |r| incidents::off_road(roads, r, incidents::half_track(rec.car)));
        assert!(!off.is_empty() && off[0].t > 3.0, "{off:?}");
        assert!(incidents::impacts(&rec).iter().all(|e| e.force > 100.0));
    }
}
