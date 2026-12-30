//! A car's own drives in the self-test, after the run's own lines: the general drives on the
//! lot, those that its file names (`game::SelfTest`), each held to the file's figures.

use super::game::{Brake, Circle, CrashGearbox, Gears, Launch, Locking, SelfTest, Slalom, Twice, Watch};
use super::{Axle, CarKind};
use crate::controls::shaping::RawInput;
use crate::selftest::{
    auto_shift, drive_path_watched, key_brake, pos2, report, run_for, speed_throttle, steer_to, trace, Checker, DriveStats, Weave,
};
use crate::sim::{Sim, DT};
use m7_physics::nalgebra::{Point3, Vector3};
use std::time::Instant;

/// The inner lane, eastbound, where the straight drives go (z) [m].
const LANE: f64 = 26.0;

/// The car on the lot: standing, the drives of its file, and back at the start.
pub(crate) fn drives(sim: &mut Sim, ck: &mut Checker, kind: CarKind, test: &SelfTest) {
    let wall = Instant::now();
    let t0 = sim.ticks;
    let mut run = Run {
        sim,
        ck: Checker {
            failures: Vec::new(),
            max_speed: 0.0,
            max_lat_g: 0.0,
            max_strain: 0.0,
            min_node_y: f64::INFINITY,
            strain: Vec::new(),
            nodes: Vec::new(),
        },
        key: kind.key(),
        label: kind.label(),
        driven: kind.traction_axle(),
    };
    run.sim.set_car(0, kind);
    run.sim.reset_cones();
    run.idle();
    run.launch(&test.launch);
    if let Some(t) = test.crash_gearbox {
        run.crash_gearbox(t);
    }
    if let Some(t) = test.gears {
        run.gears(t);
    }
    run.slalom(test.slalom);
    run.brake(test.brake);
    if let Some(t) = test.circle {
        run.circle(t);
    }
    run.ground(test);
    run.back();
    let secs = (run.sim.ticks - t0) as f64 * DT;
    println!(
        "  {} totals: {:.1} s simulated in {:.2} s wall ({:.0}x real time), max speed {:.0} km/h, max lat {:.2} g, lowest frame node {:.3} m, max beam strain {:.1e}, NaN resets {}, physics faults {}",
        run.label,
        secs,
        wall.elapsed().as_secs_f64(),
        secs / wall.elapsed().as_secs_f64(),
        run.ck.max_speed * 3.6,
        run.ck.max_lat_g,
        run.ck.min_node_y,
        run.ck.max_strain,
        run.sim.cars[0].nan_resets,
        run.sim.cars[0].faults
    );
    ck.failures.append(&mut run.ck.failures);
}

struct Run<'a> {
    sim: &'a mut Sim,
    ck: Checker,
    key: &'static str,
    label: &'static str,
    driven: Axle,
}

/// Along the inner lane.
fn along_the_lane(sim: &Sim, throttle: f64, brake: f64) -> RawInput {
    RawInput {
        steer: steer_to(sim, [pos2(sim)[0] + 30.0, LANE]),
        throttle,
        brake,
        ..Default::default()
    }
}

/// Where the car points, from straight ahead [deg].
fn heading_deg(sim: &Sim) -> f64 {
    let f = sim.cars[0].car.chassis_pose().rotation * Vector3::x();
    (-f.z).atan2(f.x).to_degrees()
}

/// The body's slip angle [deg]: the velocity's direction in the chassis frame.
fn slip_deg(sim: &Sim) -> f64 {
    let v = sim.cars[0].car.chassis_pose().rotation.inverse() * sim.cars[0].car.velocity();
    v.z.atan2(v.x.abs().max(0.5)).abs().to_degrees()
}

/// The rear wheel centres' mean height in the chassis frame [m].
fn rear_height(sim: &Sim) -> f64 {
    let pose = sim.cars[0].car.chassis_pose();
    let y = |i: usize| {
        let w = sim.cars[0].car.wheel_pose(i).translation.vector;
        pose.inverse_transform_point(&Point3::from(w)).y
    };
    0.5 * (y(2) + y(3))
}

/// How far the bottom of a rear wheel's tyre is off the ground under it [m] (positive: in the
/// air): the wheel centre's height over the terrain less the tyre's unloaded radius.
fn rear_tyre_lift(sim: &Sim, wheel: usize) -> f64 {
    let w = sim.cars[0].car.wheel_pose(wheel).translation.vector;
    w.y - sim.terrain.height(w.x, w.z) - sim.cars[0].car.params().tyre_rear.radius
}

impl Run<'_> {
    fn phase(&self, what: &str) -> String {
        format!("{} {what}", self.key)
    }

    /// Something of the car's is not as it should be, in this drive.
    fn fail(&mut self, drive: &str, what: String) {
        self.ck.fail(format!("{} {drive}: {what}", self.key));
    }

    fn for_secs(&mut self, what: &str, secs: f64, f: impl FnMut(&mut Sim) -> RawInput) {
        let phase = self.phase(what);
        run_for(self.sim, &mut self.ck, &phase, secs, f);
    }

    fn tick(&mut self, phase: &str, raw: &RawInput) {
        self.sim.tick(raw);
        self.ck.check(self.sim, phase);
    }

    /// The engine idling, the car stands where it was put.
    fn idle(&mut self) {
        if self.sim.cars[0].car.transfer_engaged() {
            self.fail("idle", "starts with the 4x4 lever in".into());
        }
        self.for_secs("idle", 1.0, |_| RawInput::default());
        let (p, start) = (pos2(self.sim), self.sim.layout.spawn.0);
        if (p[0] - start[0]).hypot(p[1] - start[1]) > 0.05 {
            self.fail("idle", format!("car crept to ({:.2}, {:.2})", p[0], p[1]));
        }
    }

    /// 3 s at full throttle on the keys, straight along the cones' line and stopping short of
    /// them: the speed, the gear, where, the driven wheels' most slip and how long it was over 0.3.
    fn full_throttle(&mut self, what: &str) -> (f64, i32, f64, f64, f64) {
        let ahead = [self.sim.layout.cones[0][0] - 12.0, 0.0];
        let wheels = self.driven.wheels();
        // (A gearbox without synchromesh is left in first.)
        let shifts = self.sim.cars[0].car.params().driveline.crash_box.is_none();
        let (mut spin, mut spinning) = (0.0f64, 0.0);
        self.for_secs(what, 3.0, |s| {
            if shifts {
                auto_shift(s, 2);
            }
            let t = s.cars[0].car.telemetry();
            let k = t.wheels[wheels.start].kappa.max(t.wheels[wheels.start + 1].kappa);
            spin = spin.max(k);
            if k > 0.3 {
                spinning += DT;
            }
            RawInput {
                steer: steer_to(s, ahead),
                throttle: 1.0,
                ..Default::default()
            }
        });
        let t = self.sim.cars[0].car.telemetry();
        (t.speed, t.gear, pos2(self.sim)[0], spin, spinning)
    }

    fn launch(&mut self, test: &Launch) {
        let label = self.label;
        let slowest = match test.twice {
            None => {
                let (v, g, x, ..) = self.full_throttle("launch");
                println!("  {label} launch: 3 s full throttle -> {:.1} km/h in gear {g}, at x = {x:.1} m", v * 3.6);
                v
            }
            Some(Twice::Transfer) => {
                let (v2, g2, x2, ..) = self.full_throttle("launch");
                self.sim.reset_to_start(0);
                self.for_secs("idle", 1.0, |_| RawInput::default());
                let _ = crate::transfer_lever::ask(&mut self.sim.cars[0], m7_physics::TransferPlace::High4);
                if !self.sim.cars[0].car.transfer_engaged() {
                    self.fail("launch", "the 4x4 lever did not engage".into());
                }
                let (v4, g4, x4, ..) = self.full_throttle("launch 4x4");
                let drive = ["front", "rear"][self.sim.cars[0].car.params().drive.driven_axle];
                println!(
                    "  {label} launch: 3 s full throttle -> {:.1} km/h in gear {g2} ({drive} drive), {:.1} km/h in gear {g4} (4x4 in), at x = {x2:.1} / {x4:.1} m",
                    v2 * 3.6,
                    v4 * 3.6
                );
                let _ = crate::transfer_lever::ask(&mut self.sim.cars[0], m7_physics::TransferPlace::High2);
                if self.sim.cars[0].car.transfer_engaged() {
                    self.fail("launch", "the 4x4 lever did not come out".into());
                }
                v2.min(v4)
            }
            Some(Twice::TractionAid) => {
                let mut with = |aid: bool| {
                    self.sim.reset_to_start(0);
                    self.for_secs("launch", 1.0, |_| RawInput::default());
                    self.sim.aids.traction = aid;
                    let end = self.full_throttle("launch");
                    self.sim.aids.traction = true;
                    end
                };
                let (v0, _, _, spin0, spinning0) = with(false);
                let (v1, g1, x1, spin, spinning) = with(true);
                let axle = match self.driven {
                    Axle::Front => "front",
                    Axle::Rear => "rear",
                };
                println!(
                    "  {label} launch: 3 s full throttle -> {:.1} km/h in gear {g1}, at x = {x1:.1} m, {axle} wheel slip up to {spin:.2} (over 0.3 for {spinning:.2} s); traction aid off: {:.1} km/h, slip up to {spin0:.2} (over 0.3 for {spinning0:.2} s)",
                    v1 * 3.6,
                    v0 * 3.6
                );
                if spinning > spinning0 {
                    self.fail("launch", format!("the traction aid let the wheels spin longer ({spinning:.2} s) than without it ({spinning0:.2} s)"));
                }
                v1
            }
        };
        if slowest < test.least {
            self.fail("launch", format!("only {slowest:.1} m/s after 3 s"));
        }
    }

    /// The gearbox without synchromesh, along the inner lane: first to second with the assist
    /// (timed from the lever to the dogs home, the HUD saying what it is doing), then at speed in
    /// second a change down to first, which would over-rev the engine: refused, second stays in.
    fn crash_gearbox(&mut self, test: CrashGearbox) {
        use m7_physics::driveline::ShiftPhase;
        let phase = self.phase("gearbox");
        self.sim.teleport(0, [-80.0, LANE], 0.0);
        self.for_secs("gearbox", 0.3, |_| RawInput::default());
        let up_to = |run: &mut Self, rpm: f64, secs: f64| {
            let mut t = 0.0;
            while run.sim.cars[0].car.telemetry().rpm < rpm && t < secs {
                let raw = along_the_lane(run.sim, 1.0, 0.0);
                run.tick(&phase, &raw);
                t += DT;
            }
        };
        up_to(self, test.up_at, 10.0);
        let engaged0 = self.sim.cars[0].car.gearbox().engagements;
        self.sim.cars[0].queue_shift(true);
        let (mut t_shift, mut said, mut ground) = (0.0, 0usize, 0.0f64);
        loop {
            let raw = along_the_lane(self.sim, 1.0, 0.0);
            self.tick(&phase, &raw);
            t_shift += DT;
            let gb = self.sim.cars[0].car.gearbox();
            ground = ground.max(gb.grind_rate);
            if matches!(gb.phase, ShiftPhase::Dog { .. }) {
                said += crate::hud::shift_note(&self.sim.cars[0].car).is_some_and(|n| n.starts_with("SHIFT 1 > 2")) as usize;
            } else if gb.gear != 1 || t_shift > 6.0 {
                // (The dogs are home; the clutch is coming back.)
                break;
            }
        }
        let gb = self.sim.cars[0].car.gearbox();
        let up_ok = gb.gear == 2 && gb.engagements == engaged0 + 1;
        up_to(self, test.down_at, 20.0);
        let (v_down, refused0) = (self.sim.cars[0].car.telemetry().speed, self.sim.cars[0].car.gearbox().refusals);
        self.sim.cars[0].queue_shift(false);
        self.for_secs("gearbox", 0.5, |s| along_the_lane(s, 0.5, 0.0));
        let t = self.sim.cars[0].car.telemetry();
        let (gear, code, refused) = (t.gear, t.shift_refusal, self.sim.cars[0].car.gearbox().refusals - refused0);
        let shown = said as f64 * DT;
        println!(
            "  {} gearbox: 1 > 2 with the assist in {t_shift:.2} s (shown on the HUD for {shown:.2} s, dogs clashing at up to {ground:.0} /s), 2 > 1 at {:.0} km/h refused {refused} time(s) ({}), gear {gear} kept",
            self.label,
            v_down * 3.6,
            crate::hud::refusal_note(code).unwrap_or("no reason given")
        );
        if !up_ok || !(0.8..3.0).contains(&t_shift) || shown < 0.9 * t_shift - 0.1 {
            self.fail("gearbox", format!("the change up took {t_shift:.2} s, shown {shown:.2} s, gear {gear}"));
        }
        if gear != 2 || code != 1 || refused != 1 {
            self.fail("gearbox", format!("change down at {:.0} km/h not refused (gear {gear}, code {code})", v_down * 3.6));
        }
    }

    /// Up through all its gears along the inner lane, until the top one pulls at a speed; then a
    /// stop on the brake key.
    fn gears(&mut self, test: Gears) {
        const WORDS: [&str; 7] = ["", "first", "second", "third", "fourth", "fifth", "sixth"];
        let phase = self.phase("gears");
        let top = self.sim.cars[0].car.params().driveline.ratios.len() as i32;
        self.sim.teleport(0, [-90.0, LANE], 0.0);
        self.for_secs("gears", 0.3, |_| RawInput::default());
        let mut gears: Vec<(i32, f64)> = Vec::new();
        let (mut t_run, x_from) = (0.0, pos2(self.sim)[0]);
        while t_run < 30.0 {
            let t = *self.sim.cars[0].car.telemetry();
            if gears.last().map(|g| g.0) != Some(t.gear) && t.gear >= 1 {
                gears.push((t.gear, t.speed * 3.6));
            }
            if t.gear == top && t.speed > test.top_kmh / 3.6 {
                break;
            }
            if t.rpm > test.up_at && (1..top).contains(&t.gear) {
                self.sim.cars[0].queue_shift(true);
            }
            let raw = along_the_lane(self.sim, test.throttle, 0.0);
            self.tick(&phase, &raw);
            t_run += DT;
        }
        let (v_top, x_top) = (self.sim.cars[0].car.telemetry().speed, pos2(self.sim)[0]);
        self.for_secs("gears", 5.0, |s| along_the_lane(s, 0.0, key_brake()));
        let end = self.sim.cars[0].car.telemetry().speed;
        let throttle = match test.throttle {
            t if t < 1.0 => format!("on {t} throttle"),
            _ => "at full throttle".into(),
        };
        let through: Vec<String> = gears.iter().map(|(g, v)| format!("{g} at {v:.0} km/h")).collect();
        println!(
            "  {} gears: changing up at {:.0} rpm {throttle}, into {}; {:.0} km/h in {} after {t_run:.1} s and {:.0} m; stopped {:.0} m further on (brake key), {:.1} km/h at the end",
            self.label,
            test.up_at,
            through.join(", "),
            v_top * 3.6,
            WORDS.get(top as usize).copied().unwrap_or("top"),
            x_top - x_from,
            pos2(self.sim)[0] - x_top,
            end * 3.6
        );
        if !gears.iter().map(|g| g.0).eq(1..=top) || t_run >= 30.0 || end > 0.5 {
            self.fail("gears", format!("{gears:?} in {t_run:.1} s, {end:.1} m/s after braking"));
        }
    }

    /// The slalom as a driver would take it: along a smooth weave through the gates at a steady
    /// speed, then straight on past the platform.
    fn slalom(&mut self, test: Slalom) {
        let phase = self.phase("slalom");
        let cones: Vec<[f64; 2]> = self.sim.layout.cones[..self.sim.layout.slalom_cones].to_vec();
        let path = Weave::new(&cones, test.offset, test.speed);
        self.sim.teleport(0, [path.x0 - test.run_up, 0.0], 0.0);
        self.for_secs("slalom", 0.3, |_| RawInput::default());
        let (mut time, mut lat, mut off, mut z_after) = (0.0, 0.0f64, 0.0f64, 0.0f64);
        let mut camber = [0.0f64; 2];
        while pos2(self.sim)[0] < path.x_end && time < test.within {
            let p = pos2(self.sim);
            let raw = path.drive(self.sim);
            self.tick(&phase, &raw);
            trace(self.sim, &phase);
            time += DT;
            let t = self.sim.cars[0].car.telemetry();
            if p[0] >= path.x0 - 2.0 * path.half {
                lat = lat.max(t.lat_g.abs());
                off = off.max((p[1] - path.z(p[0])).abs());
                for (c, w) in camber.iter_mut().zip([2, 3]) {
                    *c = c.max(t.wheels[w].camber.abs().to_degrees());
                }
            }
            if p[0] > path.x1 + 2.0 * path.half {
                z_after = z_after.max(p[1].abs());
            }
        }
        let hits = self.sim.cones[..self.sim.layout.slalom_cones].iter().filter(|c| c.hit).count();
        let leaning = match test.camber {
            true => format!(", rear camber up to {:.1} / {:.1} deg", camber[0], camber[1]),
            false => String::new(),
        };
        println!(
            "  {} slalom: {} cones 10 m apart at {:.0} km/h in {time:.1} s, peak lateral {lat:.2} g, \
             off the line by up to {off:.2} m, {z_after:.2} m off the centre line after the last cone{leaning}, cones touched {hits}",
            self.label,
            cones.len(),
            path.speed * 3.6,
        );
        if pos2(self.sim)[0] < path.x_end {
            self.fail("slalom", format!("did not finish within {:.0} s", test.within));
        }
        if hits > 0 || off > 0.6 || z_after > 1.0 || test.most_g.is_some_and(|g| lat > g) {
            self.fail(
                "slalom",
                format!("{hits} cones touched, {off:.2} m off the line, {z_after:.2} m off after, {lat:.2} g"),
            );
        }
    }

    /// A straight stop along the inner lane.
    fn brake(&mut self, test: Brake) {
        let phase = self.phase("brake");
        self.sim.teleport(0, [test.from_x, LANE], 0.0);
        self.for_secs("brake", 0.3, |_| RawInput::default());
        let mut t_run = 0.0;
        while self.sim.cars[0].car.telemetry().speed < test.kmh / 3.6 && t_run < test.within {
            auto_shift(self.sim, 4);
            let raw = along_the_lane(self.sim, 1.0, 0.0);
            self.tick(&phase, &raw);
            t_run += DT;
        }
        let (x0, v0) = (pos2(self.sim)[0], self.sim.cars[0].car.telemetry().speed);
        let mut t_stop = 0.0;
        // (When each wheel first locks, from the brake going on [s].)
        let mut locked: [Option<f64>; 4] = [None; 4];
        while self.sim.cars[0].car.velocity().norm() > 0.05 && t_stop < 10.0 {
            let raw = along_the_lane(self.sim, 0.0, 1.0);
            self.tick(&phase, &raw);
            t_stop += DT;
            let t = self.sim.cars[0].car.telemetry();
            if t.speed > 3.0 {
                for (l, w) in locked.iter_mut().zip(&t.wheels) {
                    if w.kappa < -0.5 {
                        l.get_or_insert(t_stop);
                    }
                }
            }
        }
        let dist = pos2(self.sim)[0] - x0;
        let which = format!(", wheels locked (FL FR RL RR) {:?}", locked.map(|l| l.is_some() as u8));
        let wheels = match test.locking {
            Locking::Nothing => String::new(),
            Locking::Which => which,
            Locking::InOrder => {
                let mut o: Vec<(f64, &str)> = (locked.iter().zip(["FL", "FR", "RL", "RR"]))
                    .filter_map(|(at, w)| Some(((*at)?, w)))
                    .collect();
                o.sort_by(|a, b| a.0.total_cmp(&b.0));
                let s: Vec<String> = o.iter().map(|(at, w)| format!("{w} at {at:.2} s")).collect();
                let order = if s.is_empty() { "none".into() } else { s.join(", ") };
                format!("{which} in the order {order}")
            }
        };
        println!(
            "  {} brake: 0-{:.0} km/h in {t_run:.1} s, stop in {dist:.1} m ({t_stop:.1} s){wheels}, heading at rest {:.1} deg (straight ahead: 0)",
            self.label,
            v0 * 3.6,
            heading_deg(self.sim)
        );
        if t_run >= test.within || t_stop >= 10.0 || !(test.stop.0..test.stop.1).contains(&dist) {
            self.fail(
                "brake",
                format!("0-{:.0} in {t_run:.1} s, stop {dist:.1} m in {t_stop:.1} s", test.kmh),
            );
        }
    }

    /// Constant radius: right-handed round the donut circle 16 m out, the speed rising slowly
    /// until the car leaves the line (or its tail steps out); what it held before that, and what
    /// the drive watches on the way.
    fn circle(&mut self, test: Circle) {
        const RADIUS: f64 = 16.0;
        const LIMIT: f64 = 45.0;
        // (The right rear wheel is the inside one.)
        const INSIDE: usize = 3;
        let phase = self.phase("circle");
        let tail = test.watch == Watch::Tail;
        let c = self.sim.layout.circle_centre;
        self.sim.teleport(0, [c[0] - 8.0, c[1] - RADIUS], 0.0);
        self.for_secs("circle", 0.3, |_| RawInput::default());
        let (mut time, mut steady, mut wide) = (0.0, 0.0f64, 0.0f64);
        let (mut spin, mut spin_g, mut spinning) = (0.0f64, 0.0f64, 0.0f64);
        let (mut lift, mut lift_g, mut lift_v) = (0.0f64, 0.0f64, 0.0f64);
        let (h0, mut jack, mut jack_g) = (rear_height(self.sim), 0.0f64, 0.0f64);
        let (mut slip_max, mut out) = (0.0f64, None);
        let (from, rise, most) = test.speed;
        while time < LIMIT {
            let p = pos2(self.sim);
            let v = self.sim.cars[0].car.telemetry().speed;
            let th = (p[1] - c[1]).atan2(p[0] - c[0]);
            let ld = (0.6 * v).max(6.0);
            let a = th + ld / RADIUS;
            let target = Point3::new(c[0] + RADIUS * a.cos(), 0.0, c[1] + RADIUS * a.sin());
            let l = self.sim.cars[0].car.chassis_pose().inverse_transform_point(&target);
            let d2 = (l.x * l.x + l.z * l.z).max(1.0);
            let wb = self.sim.cars[0].car.params().wheelbase;
            let lock = self.sim.cars[0].car.info().full_lock_deg.abs().to_radians();
            let steer = (1.2 * (2.0 * l.z / d2 * wb).atan() / lock).clamp(-1.0, 1.0);
            let (throttle, brake) = speed_throttle(self.sim, (from + rise * time).min(most));
            auto_shift(self.sim, test.top_gear);
            let raw = RawInput {
                steer,
                throttle,
                brake,
                direct_steer: true,
                ..Default::default()
            };
            self.tick(&phase, &raw);
            time += DT;
            let t = self.sim.cars[0].car.telemetry();
            let r_now = (p[0] - c[0]).hypot(p[1] - c[1]);
            // (A tail that steps out may take the car inside the line too.)
            let off = if tail { (r_now - RADIUS).abs() } else { r_now - RADIUS };
            if time > 3.0 {
                let slip = slip_deg(self.sim);
                slip_max = slip_max.max(slip);
                wide = wide.max(off);
                if off < 1.0 && (!tail || slip < 6.0) {
                    steady = steady.max(t.lat_g.abs());
                }
                if tail && slip > 10.0 {
                    out = Some((t.speed * 3.6, time));
                    break;
                }
                let k = t.wheels[INSIDE].kappa;
                if k > spin {
                    (spin, spin_g) = (k, t.lat_g.abs());
                }
                if k > 0.3 {
                    spinning += DT;
                }
                let j = h0 - rear_height(self.sim);
                if j > jack && off < 1.0 {
                    (jack, jack_g) = (j, t.lat_g.abs());
                }
                let h = rear_tyre_lift(self.sim, INSIDE);
                if h > lift {
                    (lift, lift_g, lift_v) = (h, t.lat_g.abs(), t.speed);
                }
            }
            if off > 4.0 {
                break;
            }
        }
        let held = format!("  {} constant radius 16 m: held up to {steady:.2} g within 1 m of the line", self.label);
        // (What is watched is measured, not required: an open differential lets the inside wheel go
        // when the load comes off it, and a stiff car's just clears the road at the limit.)
        match test.watch {
            Watch::InsideRearLift => println!(
                "{held}, ran {wide:.1} m wide after {time:.1} s; inside rear tyre off the ground by up to {:.0} mm (at {lift_g:.2} g, {:.0} km/h)",
                lift * 1000.0,
                lift_v * 3.6
            ),
            Watch::InsideRearSpin => println!(
                "{held}, at most {wide:.1} m wide; {}; inside rear wheel slip up to {spin:.2} (at {spin_g:.2} g; over 0.3 for {spinning:.1} s)",
                match time >= LIMIT {
                    true => "the run ended on its 45 s limit, not by running 4 m wide".to_string(),
                    false => format!("ended 4 m wide after {time:.1} s"),
                }
            ),
            Watch::Tail => println!(
                "{held} with the body's slip under 6 deg, at most {wide:.1} m off it; {}; the tail up to {:.0} mm higher on its swing axles (at {jack_g:.2} g); inside rear wheel slip up to {spin:.2} (at {spin_g:.2} g; over 0.3 for {spinning:.1} s)",
                match out {
                    Some((kmh, at)) => format!("the tail stepped out (slip past 10 deg) at {kmh:.0} km/h after {at:.1} s"),
                    None if time >= LIMIT => format!("the run ended on its 45 s limit, the body's slip up to {slip_max:.1} deg"),
                    None => format!("ended 4 m off the line after {time:.1} s, the body's slip up to {slip_max:.1} deg"),
                },
                jack * 1000.0
            ),
        }
        if steady < test.least_g {
            self.fail("circle", format!("{steady:.2} g held"));
        }
        self.for_secs("circle", 3.0, |_| RawInput {
            brake: key_brake(),
            ..Default::default()
        });
    }

    /// The speed bump at 30 km/h and the square 120 mm kerb at walking pace (the kerb of the run's
    /// own last terrain case); for a car whose underbody is watched, the kerb strip too.
    fn ground(&mut self, test: &SelfTest) {
        const KMH_30: f64 = 30.0 / 3.6;
        const NORTH: f64 = -std::f64::consts::FRAC_PI_2;
        let (from_x, within) = test.bump;
        let st = self.over(
            ("bump", "speed bump 30 km/h", test.underbody.then_some("over the bump")),
            [from_x, 48.2],
            0.0,
            &[[-12.0, 48.2], [-2.0, 48.2]],
            KMH_30,
            within,
        );
        if !st.reached || st.wheel_ground.iter().any(|&h| h < 0.05) {
            self.fail("bump", format!("wheels did not all ride over ({:?})", st.wheel_ground));
        }
        let mut kerb = "square 120 mm kerb at walking pace".to_string();
        if !test.kerb_note.is_empty() {
            kerb += &format!(", {}", test.kerb_note);
        }
        self.over(
            ("kerb", &kerb, test.underbody.then_some("over the kerb")),
            [88.0, 9.0],
            NORTH,
            &[[88.0, 18.0]],
            1.4,
            8.0,
        );
        if test.underbody {
            self.over(
                ("kerb strip", "along the 45 mm kerb strip at 30 km/h", Some("on the strip")),
                [5.0, 10.5],
                0.0,
                &[[14.0, 10.5], [32.0, 10.5]],
                KMH_30,
                10.0,
            );
        }
    }

    /// A drive over something: its phase, its words, and where the underbody's clearance is told.
    fn over(&mut self, what: (&str, &str, Option<&str>), start: [f64; 2], yaw: f64, way: &[[f64; 2]], speed: f64, secs: f64) -> DriveStats {
        let (phase, words, told) = what;
        let phase = self.phase(phase);
        let mut under = Clearance::default();
        let st = drive_path_watched(self.sim, &mut self.ck, &phase, start, yaw, way, speed, secs, |s| {
            if told.is_some() {
                under.sample(s);
            }
        });
        report(&format!("{} {words}", self.label), &st, self.sim);
        if let Some(place) = told {
            let (n, h, near) = under.lowest(0.02);
            println!("    lowest body point {place}: {n} {:.0} mm clear; within 20 mm: {near:?}", h * 1000.0);
        }
        st
    }

    /// Back at the start, it stands there.
    fn back(&mut self) {
        self.sim.reset_to_start(0);
        self.for_secs("reset", 3.0, |_| RawInput::default());
        let (p, start) = (pos2(self.sim), self.sim.layout.spawn.0);
        if (p[0] - start[0]).hypot(p[1] - start[1]) > 0.1 || self.sim.cars[0].car.velocity().norm() > 0.05 {
            self.fail("reset", "car not settled at the start".into());
        }
    }
}

/// The body's contact points nearest the ground in a drive: for each named underbody
/// point (`BodyContact::points`, its own offset included) the least clearance seen over the
/// terrain under it [m].
#[derive(Default)]
struct Clearance {
    nodes: Vec<m7_physics::nalgebra::Point3<f64>>,
    min: Vec<(String, f64)>,
}

impl Clearance {
    fn sample(&mut self, sim: &Sim) {
        let p = sim.cars[0].car.params();
        let names = &sim.cars[0].car.frame_model().def.names;
        if self.min.is_empty() {
            self.min = names.iter().map(|n| (n.clone(), f64::INFINITY)).collect();
        }
        sim.cars[0].car.deformed_nodes(1.0, &mut self.nodes);
        let pose = sim.cars[0].car.chassis_pose();
        for (i, n) in names.iter().enumerate() {
            let base = n.trim_end_matches("_l").trim_end_matches("_r");
            let Some(&(_, dy)) = p.body.contact.points.iter().find(|(c, _)| c == base) else {
                continue;
            };
            let w = pose * (self.nodes[i] + Vector3::new(0.0, dy, 0.0));
            let h = w.y - sim.terrain.height(w.x, w.z);
            if h < self.min[i].1 {
                self.min[i].1 = h;
            }
        }
    }

    /// The lowest point and its clearance, and the points that came within `touch` [m].
    fn lowest(&self, touch: f64) -> (String, f64, Vec<String>) {
        let (n, h) = self
            .min
            .iter()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .cloned()
            .unwrap_or_default();
        let near = self
            .min
            .iter()
            .filter(|(_, h)| *h < touch)
            .map(|(n, _)| n.clone())
            .collect();
        (n, h, near)
    }
}
