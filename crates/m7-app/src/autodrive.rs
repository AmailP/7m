//! The driver that needs no hands (`--autodrive`): along a road of the world, over the lot, down a
//! lane of the training area, or straight back. It gives what a player's devices would
//! (`RawInput`). A drive has a driver of its own, so any number of them run side by side.

use crate::controls::shaping::RawInput;
use crate::sim::Sim;
use m7_scene::roads::{Roads, Stretch, Which, AROUND};

/// The speed the driver keeps on a road unless another is asked for [km/h].
const KMH: f64 = 50.0;

/// The driver of one drive: what was asked of it, and what it keeps from tick to tick.
#[derive(Clone, Debug)]
pub struct Autodrive {
    /// The road it follows, by name (none: the main road, road 0).
    road: Option<String>,
    /// The speed it keeps on a road [km/h].
    kmh: f64,
    /// It backs the car straight up instead.
    reverse: bool,
    /// The number of the road `road` names, once it is found.
    kept: Option<u32>,
    /// The tick of the last gear change, on a road or backwards.
    last_shift: u64,
    /// The lane of the training area the drive started in (its centre line's z).
    lane: Option<f64>,
    /// How much throttle the wheelspin leaves in that lane.
    feather: f64,
    /// The slide on the lot: the rear slip angle [deg], its rate [deg/s], and the tick they are of.
    slide: (f64, f64, u64),
}

impl Default for Autodrive {
    fn default() -> Autodrive {
        Autodrive::new(None, None, false)
    }
}

impl Autodrive {
    /// A driver at the start of a drive: along `road` (`--bench-road`; none: the main road) at
    /// `kmh` (`--bench-speed`), or straight back (`--autodrive-reverse`).
    pub fn new(road: Option<String>, kmh: Option<f64>, reverse: bool) -> Autodrive {
        Autodrive {
            road,
            kmh: kmh.unwrap_or(KMH).clamp(5.0, 250.0),
            reverse,
            kept: None,
            last_shift: 0,
            lane: None,
            feather: 0.0,
            slide: (0.0, 0.0, 0),
        }
    }

    /// Scripted driving for `--autodrive` (demo / screenshots): pull away, take second, turn
    /// in and hold a power slide on the throttle with opposite lock. Inputs go in directly,
    /// like a steering wheel and pedals (no shaping, no aids). On a road scene: follow the
    /// road instead (`on_the_road`). An error: the road asked for is not there, or its name fits several.
    pub fn drive(&mut self, sim: &mut Sim) -> Result<RawInput, String> {
        if self.reverse {
            return Ok(straight_back(sim, &mut self.last_shift));
        }
        if sim.roads().is_some() {
            // (scene bricks: the car is still to be put where it was asked for)
            return if sim.world_place.is_some() { Ok(RawInput::default()) } else { self.on_the_road(sim) };
        }
        if let Some(lane) = self.area_lane(sim) {
            return Ok(soft_ground(sim, lane, &mut self.feather));
        }
        let (gear, speed) = (
            sim.cars[0].car.telemetry().gear,
            sim.cars[0].car.telemetry().speed,
        );
        if gear == 1 && speed > 8.0 {
            sim.cars[0].queue_shift(true);
        }
        let t = sim.cars[0].car.telemetry();
        let time = sim.ticks as f64 * crate::sim::DT;
        let mut r = RawInput {
            direct_steer: true,
            direct_pedals: true,
            ..Default::default()
        };
        // Rear slip angle, signed so that a slide in a right-hand turn is positive.
        let slide = 0.5 * (t.wheels[2].alpha + t.wheels[3].alpha).to_degrees();
        // Slide rate (deg/s) from the previous call, so opposite lock leads the slide.
        let (prev, rate, tick) = self.slide;
        let dticks = sim.ticks.saturating_sub(tick).max(1);
        let raw_rate = ((slide - prev) / (dticks as f64 * crate::sim::DT)).clamp(-200.0, 200.0);
        let rate = rate * 0.8 + raw_rate * 0.2;
        self.slide = (slide, rate, sim.ticks);
        if time < 2.4 {
            r.throttle = if t.speed < 8.5 { 0.7 } else { 0.1 };
        } else {
            let lead = slide + 0.25 * rate;
            r.steer = (0.75 - 0.055 * (lead - 4.0).max(0.0)).clamp(-0.9, 0.75);
            r.throttle = (0.55 + 0.04 * (26.0 - lead)).clamp(0.2, 1.0);
        }
        if std::env::var_os("M7_TRACE").is_some() && sim.ticks % 100 == 0 {
            eprintln!(
                "auto t={time:.1} v={:.0}km/h g{} slide={slide:.0} steer={:.2} thr={:.2}",
                t.speed * 3.6,
                t.gear,
                r.steer,
                r.throttle
            );
        }
        Ok(r)
    }

    /// `--autodrive` on a road scene: follow the right-hand lane centre of the main road (or
    /// of the road asked for) at about 50 km/h (pure pursuit on the road samples),
    /// slowing for tight bends.
    fn on_the_road(&mut self, sim: &mut Sim) -> Result<RawInput, String> {
        let tl = *sim.cars[0].car.telemetry();
        let pose = sim.cars[0].car.chassis_pose();
        let f = pose.rotation * m7_physics::nalgebra::Vector3::x();
        let yaw = (-f.z).atan2(f.x);
        let cg = sim.cars[0].car.cg_position();
        let mut r = RawInput {
            direct_steer: true,
            direct_pedals: true,
            ..Default::default()
        };
        let p = [cg.x, cg.z];
        let read = sim.world.as_ref().is_none_or(|w| w.ready_within(p, crate::landing::ROAD_REACH));
        let Some(roads) = sim.roads() else {
            return Ok(r);
        };
        let Some(on) = self.street(roads, p, read)? else {
            return Ok(r);
        };
        let ((t, ri), s) = (on.on_part(), on.s);
        let dir = if (yaw - on.yaw).cos() >= 0.0 { 1.0 } else { -1.0 };
        let lane = |s: f64| dir * crate::scene::lane_offset(on.section(s)).max(1.5);
        let v = tl.speed;
        let look = (0.9 * v).max(7.0);
        let (tp, _, _) = t.road_point(ri, s + dir * look, lane(s + dir * look));
        let fh = [f.x, f.z];
        let fl = fh[0].hypot(fh[1]).max(1e-9);
        let fh = [fh[0] / fl, fh[1] / fl];
        let rel = [tp[0] - cg.x, tp[1] - cg.z];
        let right = [-fh[1], fh[0]];
        let alpha = (rel[0] * right[0] + rel[1] * right[1]).atan2(rel[0] * fh[0] + rel[1] * fh[1]);
        let wb = sim.cars[0].car.params().wheelbase;
        let delta = (2.0 * wb * alpha.sin() / look).atan();
        // Road-wheel angle at full lock.
        let full = sim.cars[0].kind.autodrive_full_lock(&sim.cars[0].car);
        r.steer = (delta / full).clamp(-1.0, 1.0);
        // Target speed: 50 km/h, less where the road ahead bends tightly (lateral 0.6 g).
        let mut kmax: f64 = 0.0;
        for k in 0..8 {
            let sa = s + dir * (5.0 + 6.0 * k as f64);
            let (_, y0, _) = t.road_point(ri, sa, 0.0);
            let (_, y1, _) = t.road_point(ri, sa + 3.0, 0.0);
            let dyaw = ((y1 - y0 + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
                - std::f64::consts::PI)
                / 3.0;
            kmax = kmax.max(dyaw.abs());
        }
        // Stop short of the end barriers.
        let open = on.open_ends();
        let to_end = if dir > 0.0 { open[1] - s } else { s - open[0] };
        let v_end = (2.0 * 4.0 * (to_end - 25.0).max(0.0)).sqrt();
        let v_set = (self.kmh / 3.6f64)
            .min((0.6 * 9.81 / kmax.max(1e-4)).sqrt())
            .min(v_end);
        let e = v_set - v;
        r.throttle = (0.2 + 0.25 * e).clamp(0.0, 1.0);
        r.brake = (-0.25 * e - 0.2).clamp(0.0, 1.0);
        // Inside the stopping distance (25 m before the barrier): no throttle at all, brake to
        // a stop and hold it there (the throttle offset above would otherwise creep on).
        if v_end <= 0.0 {
            r.throttle = 0.0;
            r.brake = r.brake.max(0.6);
            r.handbrake = if v < 0.5 { 1.0 } else { 0.0 };
        }
        // One shift at a time, at most one a second.
        let gear = tl.gear;
        let last = self.last_shift;
        // Up at 5500 rpm (500 under a lower limiter), up to the top gear.
        let up_rpm = 5500f64.min(sim.cars[0].car.params().engine.limiter_rpm - 500.0);
        let top = sim.cars[0].car.params().driveline.ratios.len() as i32;
        if sim.ticks.saturating_sub(last) > 1000 || last > sim.ticks {
            let shift = if gear <= 0 || (tl.rpm > up_rpm && gear < top) {
                Some(true)
            } else if tl.rpm < 1800.0 && gear > 1 {
                Some(false)
            } else {
                None
            };
            if let Some(up) = shift {
                sim.cars[0].queue_shift(up);
                self.last_shift = sim.ticks;
            }
        }
        Ok(r)
    }

    /// The road to follow, at `p`: the scene's route, or the road asked for by
    /// name, the nearest of that name, else of the one name that holds it ("Ruggero": Corso
    /// Ruggero). It is looked up once and kept by its number. A name the scene does not have
    /// (on scene bricks: near the car), or a part of more than one name, is an error: a drive
    /// on another road than the one asked for would show the wrong place. (`read`:
    /// whether the ground round the car is read as far as a name is looked for.)
    fn street(&mut self, roads: &dyn Roads, p: [f64; 2], read: bool) -> Result<Option<Stretch>, String> {
        let on = |which| roads.street_at(p[0], p[1], f64::INFINITY, which);
        let Some(name) = self.road.as_deref() else {
            // (as far as scene bricks have their ground round the car)
            return Ok(roads.street_at(p[0], p[1], AROUND, Which::Route));
        };
        if let Some(o) = self.kept.and_then(|id| on(Which::Road(id))) {
            return Ok(Some(o));
        }
        if self.kept.is_some() && roads.parts_near(p[0], p[1], AROUND).iter().all(|t| t.scene().roads.iter().all(|r| !r.name.contains(name))) {
            // (driven on it before, and none of its ground is here)
            return Ok(None);
        }
        if !read {
            return Ok(None);
        }
        let parts = roads.parts_near(p[0], p[1], f64::INFINITY);
        let all = parts.iter().flat_map(|t| t.scene().roads.iter());
        let mut names: Vec<&str> = all.map(|r| r.name.as_str()).filter(|n| n.contains(name)).collect();
        names.sort_unstable();
        names.dedup();
        let full = match names.as_slice() {
            v if v.contains(&name) => name,
            [one] => one,
            [] => return Err(format!("this scene has no road named '{name}'")),
            many => return Err(format!("'{name}' is in more than one road's name: {}", many.join(", "))),
        };
        let found = on(Which::Named(full));
        if let Some(o) = &found {
            self.kept = Some(o.whole().id);
        }
        Ok(found)
    }

    /// The lane when the car started the drive in the lot's training area (decided on its first
    /// ticks: a car that drives into the area from the lot keeps the lot's script).
    fn area_lane(&mut self, sim: &Sim) -> Option<f64> {
        if sim.ticks < 100 {
            let p = sim.cars[0].car.cg_position();
            self.lane = crate::training::Area::covers(p.x, p.z).then_some(p.z);
        }
        self.lane
    }
}

/// `--autodrive` from a start point of the training area (`--at gravel`, ...): west down
/// the lane at up to 8 m/s (feathering the throttle against wheelspin, as a driver on
/// soft ground would) for 5 s, then 4 s weaving 3 m either side of the centre line on
/// the throttle (the tyres slide), then the brakes hard, then held still. For pictures
/// of the marks and recordings of the ground's sound on every surface.
///
/// This is one tick of that script (`sim.ticks` counted from its start) along z = `lane`.
/// `feather`: how much throttle the wheelspin leaves, the caller's between ticks.
pub(crate) fn soft_ground(sim: &mut Sim, lane: f64, feather: &mut f64) -> RawInput {
    let (gear, speed) = (
        sim.cars[0].car.telemetry().gear,
        sim.cars[0].car.telemetry().speed,
    );
    if gear == 1 && speed > 6.0 {
        sim.cars[0].queue_shift(true);
    }
    let t = sim.cars[0].car.telemetry();
    let time = sim.ticks as f64 * crate::sim::DT;
    let p = sim.cars[0].car.params();
    let rim = (0..4)
        .map(|k| {
            let r = if k < 2 {
                p.tyre_front.radius
            } else {
                p.tyre_rear.radius
            };
            t.wheels[k].spin_speed * r
        })
        .fold(f64::MIN, f64::max);
    let v = t.speed.max(0.0);
    if sim.ticks < 100 {
        *feather = 1.0;
    }
    // The fastest rim at most 25 % (plus 0.3 m/s) ahead of the car.
    *feather = (*feather + (1.25 * v + 0.3 - rim) * 2.0 * crate::sim::DT).clamp(0.2, 1.0);
    let cg = sim.cars[0].car.cg_position();
    let aim_z = if (5.0..9.0).contains(&time) {
        lane + 3.0 * (std::f64::consts::TAU * (time - 5.0) / 2.0).sin()
    } else {
        lane
    };
    let local = sim.cars[0]
        .car
        .chassis_pose()
        .inverse_transform_point(&m7_physics::nalgebra::Point3::new(cg.x - 12.0, 0.0, aim_z));
    let steer = (3.0 * local.z.atan2(local.x.max(0.1))).clamp(-1.0, 1.0);
    let (throttle, brake) = if time < 9.0 {
        let want = if time < 5.0 { 8.0 } else { 10.0 };
        (((want - v) * 0.5 + 0.3).clamp(0.0, 1.0).min(*feather), 0.0)
    } else {
        (0.0, 0.9)
    };
    RawInput {
        steer,
        throttle,
        brake,
        direct_pedals: true,
        ..Default::default()
    }
}

/// `--autodrive-reverse` (pictures of the reverse view): select reverse, one gear down at
/// a time once the car is still, then back straight up at a parking pace, the throttle and
/// brake on a simple speed loop. A picture tool, not a driver model: every figure below
/// is an estimate, set by eye on the roadster and the lot's asphalt. `last_shift`: the tick of
/// the last gear change, the driver's between ticks.
fn straight_back(sim: &mut Sim, last_shift: &mut u64) -> RawInput {
    // Target speed backwards [m/s] (a parking pace, about 5 km/h).
    const PACE: f64 = 1.5;
    // Held still for the gear changes: below this speed [m/s], a shift at most every
    // 30 ticks (0.03 s; a change under way is waited for), on this much brake.
    const STILL: f64 = 0.2;
    const HOLD_BRAKE: f64 = 0.3;
    // Speed loop: throttle per m/s of error plus a base that keeps the car rolling at idle
    // load, brake per m/s over the pace, both capped to keep the start gentle.
    const THR_GAIN: f64 = 0.4;
    const THR_BASE: f64 = 0.15;
    const BRK_GAIN: f64 = 0.5;
    const CAP: f64 = 0.6;
    let (gear, speed) = (
        sim.cars[0].car.telemetry().gear,
        sim.cars[0].car.telemetry().speed,
    );
    let mut r = RawInput {
        direct_pedals: true,
        ..Default::default()
    };
    if gear >= 0 {
        let due = sim.ticks.saturating_sub(*last_shift) >= 30 || *last_shift > sim.ticks;
        if speed.abs() < STILL && due && !sim.cars[0].shift_busy() {
            sim.cars[0].queue_shift(false);
            *last_shift = sim.ticks;
        }
        r.brake = HOLD_BRAKE;
        return r;
    }
    let err = -PACE - speed;
    if err < 0.0 {
        r.throttle = (-err * THR_GAIN + THR_BASE).clamp(0.0, CAP);
    } else {
        r.brake = (err * BRK_GAIN).clamp(0.0, CAP);
    }
    r
}

#[cfg(test)]
mod tests {
    /// `--autodrive` along the made-up country's main road, 2 km over a bridge and through a
    /// tunnel, each way: no wheel leaves the asphalt (paint counts), nothing is hit (rails,
    /// walls, parapets, the bore), and the car stops short of the road's end and stays there.
    #[test]
    fn autodrive_both_ways_through_a_world() {
        use m7_scene::roads::Which;
        let m = crate::made::middle(crate::made::cell());
        for (name, x, yaw) in [("east", -960.0, 0.0), ("west", 960.0, std::f64::consts::PI)] {
            let mut sim = crate::road_bricks_tests::in_world(crate::world_folders::country(), None);
            // (on the right of the way it goes)
            let z = if yaw == 0.0 { 1.75 } else { -1.75 };
            for _ in 0..2 {
                sim.teleport_level(0, [m[0] + x, m[1] + z], yaw, 30.0);
                crate::lot_brick::settle(&mut sim);
            }
            let from = sim.cars[0].car.cg_position();
            let mut driver = super::Autodrive::default();
            let (mut peak, mut off, mut held) = (0.0f64, 0, 0);
            for _ in 0..240_000 {
                let raw = driver.drive(&mut sim).unwrap();
                sim.advance(crate::sim::DT, &raw);
                peak = peak.max(sim.cars[0].stats.force);
                let tel = sim.cars[0].car.telemetry();
                let w = sim.world.as_ref().unwrap();
                let on = |c: &m7_physics::nalgebra::Point3<f64>| {
                    let t = w.terrain.tile_at(c.x, c.z).expect("the ground under the car");
                    matches!(t.terrain.surface_near(c.x, c.z, c.y + 0.3).0, m7_scene::Surface::Asphalt | m7_scene::Surface::Paint)
                };
                off += tel.wheels.iter().filter(|q| q.fz > 10.0 && !on(&q.contact)).count();
                let gone = (sim.cars[0].car.cg_position() - from).norm();
                held = if gone > 1000.0 && tel.speed < 0.05 { held + 1 } else { 0 };
                if held == 5000 {
                    break;
                }
            }
            let p = sim.cars[0].car.cg_position();
            let on = sim.roads().unwrap().street_at(p.x, p.z, 20.0, Which::Any).expect("on the road");
            let left = if yaw == 0.0 { on.open_ends()[1] - on.s } else { on.s - on.open_ends()[0] };
            println!("{name}: {:.0} m driven, {left:.1} m short of the end; peak force {peak:.0} N, {off} wheel ticks off the asphalt", (p - from).norm());
            assert!(held == 5000 && (5.0..40.0).contains(&left), "{name}: {left:.1} m before the end, still for {held} ticks");
            assert!((p - from).norm() > 1850.0, "{name}");
            assert!(peak < 1.0 && off == 0, "{name}: {peak:.0} N, {off} wheel ticks off the asphalt");
        }
    }

    /// Two drives a tick in turns, on the lot and down a lane of the training area, go as each goes by
    /// itself: what a driver keeps is its own.
    #[test]
    fn two_drives_side_by_side_keep_apart() {
        let start = |at: Option<&str>| {
            let mut sim = crate::sim::Sim::new();
            if let Some(at) = at {
                let (p, yaw) = crate::training::Area::shared().start(at).unwrap();
                sim.teleport(0, p, yaw);
                sim.ticks = 0;
            }
            (sim, super::Autodrive::default())
        };
        let tick = |(sim, driver): &mut (crate::sim::Sim, super::Autodrive)| {
            let raw = driver.drive(sim).unwrap();
            sim.tick(&raw);
        };
        let end = |(sim, _): &(crate::sim::Sim, super::Autodrive)| {
            let p = sim.cars[0].car.cg_position();
            [p.x, p.y, p.z].map(f64::to_bits)
        };
        let places = [None, Some("gravel")];
        let alone = places.map(|at| {
            let mut one = start(at);
            (0..6000).for_each(|_| tick(&mut one));
            end(&one)
        });
        let mut both = places.map(start);
        for _ in 0..6000 {
            both.iter_mut().for_each(tick);
        }
        assert_eq!(both.each_ref().map(end), alone);
        assert_ne!(alone[0], alone[1]);
    }
}
