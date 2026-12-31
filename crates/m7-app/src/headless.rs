//! `--headless [S]`: the car drives itself (`autodrive`) with no engine, no window and no device, as
//! fast as the machine goes, and what came of the drive is printed: how it went every
//! `EVERY_S`, where it left the asphalt, what it hit, and where it stopped for want of ground.
//! It asks "does the car get through", not how the road looks or how fast it is drawn.

use crate::autodrive::Autodrive;
use crate::controls::shaping::RawInput;
use crate::sim::Sim;
use bevy::platform::time::Instant;

/// How long it drives unless told [s of the game's time].
pub const SECONDS: f64 = 60.0;
/// A line is printed this often [s of the game's time].
const EVERY_S: f64 = 10.0;
/// The driver looks, and a row is written, this often [s]: a frame of the game at 60 a second.
const FRAME_S: f64 = 1.0 / 60.0;
/// Slower than this the car stands [m/s].
const STANDING: f64 = 0.1;

/// What came of a drive.
pub struct Drive {
    /// Its rows, a recording as the game writes one (`--where`, `--replay`).
    pub rows: String,
    /// How far it went [m], and in what time [s of the game's].
    pub metres: f64,
    pub seconds: f64,
    /// How long of it the car stood [s].
    pub stood: f64,
    /// Why it ended before its time.
    pub ended: Option<String>,
}

impl Drive {
    fn row(&mut self, sim: &Sim, raw: &RawInput, cost: [f64; 3]) {
        self.rows += &crate::recorder::recorded(sim, raw, cost);
        self.rows.push('\n');
    }
}

/// Drives `sim` for `seconds`, telling each printed line to `say`. The ground is waited for, so a
/// fast drive finds the same road as a slow one.
pub fn drive(sim: &mut Sim, driver: &mut Autodrive, seconds: f64, mut say: impl FnMut(String)) -> Drive {
    let mut out = Drive { rows: crate::recorder::csv_header() + "\n", metres: 0.0, seconds: 0.0, stood: 0.0, ended: None };
    // (a place asked for that has no ground or no road: the car would drive from elsewhere)
    sim.world_said = None;
    let put = there(sim).and_then(|()| sim.world_said.take().map_or(Ok(()), |(e, _)| Err(e)));
    if let Err(e) = put {
        out.ended = Some(e);
        return out;
    }
    let (faults, first) = (sim.cars[0].faults, sim.ticks);
    let (mut last, mut cost, mut next, mut raw) = (sim.cars[0].car.cg_position(), [0.0; 3], 0.0, RawInput::default());
    while out.ended.is_none() {
        if out.seconds >= next {
            next += EVERY_S;
            say(line(sim, out.seconds, out.metres));
        }
        if out.seconds >= seconds {
            break;
        }
        match driver.drive(sim) {
            Ok(asked) => raw = asked,
            Err(e) => {
                out.ended = Some(e);
                break;
            }
        }
        // (Written before the frame's ticks, as the game does. It has the peak force of the frame
        // before, which the wait for the ground clears: so the wait comes after.)
        out.row(sim, &raw, cost);
        if let Err(e) = there(sim) {
            out.ended = Some(e);
            return out;
        }
        let t0 = Instant::now();
        let ticks = sim.advance(FRAME_S, &raw);
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        cost = [ms, ms, ticks as f64];
        let now = sim.cars[0].car.cg_position();
        out.metres += (now - last).norm();
        last = now;
        let t = (sim.ticks - first) as f64 * crate::sim::DT;
        if sim.cars[0].car.velocity().norm() < STANDING {
            out.stood += t - out.seconds;
        }
        out.seconds = t;
        if sim.cars[0].faults != faults {
            let what = sim.cars[0].fault_message().unwrap_or("the car was put back at its start");
            out.ended = Some(format!("a physics fault: {what}"));
        }
    }
    // (the last frame's: what it hit)
    if out.seconds > 0.0 {
        out.row(sim, &raw, cost);
    }
    out
}

/// Waits for the ground a road's reach round the car, and for the car to stand on it.
fn there(sim: &mut Sim) -> Result<(), String> {
    crate::last_drive::ground(sim)?;
    let p = sim.cars[0].car.cg_position();
    match sim.world.clone() {
        Some(w) if !w.read_round([p.x, p.z], &mut sim.layout) => {
            Err(format!("the ground round {:.0}, {:.0} could not be read", p.x, p.z))
        }
        _ => Ok(()),
    }
}

/// Where the car is and how it goes.
fn line(sim: &Sim, t: f64, metres: f64) -> String {
    let (p, tel) = (sim.cars[0].car.cg_position(), sim.cars[0].car.telemetry());
    let on = sim.road_position(0).and_then(|(_, s, d)| {
        let road = sim.roads()?.street_at(p.x, p.z, m7_scene::roads::AROUND, m7_scene::roads::Which::Any)?;
        let name = &road.road().name;
        let name = if name.is_empty() { format!("road {}", road.whole().id) } else { name.clone() };
        Some(format!("  {name} at {s:.0} m, {d:+.1} m from its middle"))
    });
    format!(
        "{t:6.1} s  {metres:6.0} m driven  {:3.0} km/h  gear {}  at {:.0}, {:.0}{}",
        tel.speed * 3.6,
        tel.gear,
        p.x,
        p.z,
        on.unwrap_or_default()
    )
}

/// The command: drives and prints; `log`: the file its rows are written to. Whether the whole time
/// was driven and the file written.
pub fn run(sim: &mut Sim, driver: &mut Autodrive, seconds: f64, log: Option<&str>) -> bool {
    let t0 = Instant::now();
    println!("{}, {}, {seconds} s", sim.cars[0].kind.label(), sim.scene.label());
    let d = drive(sim, driver, seconds, |l| println!("{l}"));
    let ours = t0.elapsed().as_secs_f64();
    println!("driven: {:.0} m in {:.1} s, {:.1} s of them standing; it took {ours:.1} s", d.metres, d.seconds, d.stood);
    let mut whole = d.ended.is_none();
    if let Some(e) = &d.ended {
        eprintln!("7m --headless: stopped after {:.1} s: {e}", d.seconds);
    }
    if d.seconds > 0.0 {
        if let Some(Err(e)) = log.map(|path| std::fs::write(path, &d.rows)) {
            eprintln!("7m --headless: --log: {e}");
            whole = false;
        }
        match crate::incidents::parse(&d.rows) {
            Ok(rec) => {
                let there = sim.scene != crate::scene::SceneId::Lot;
                crate::incidents::report(&rec, sim, there);
            }
            Err(e) => println!("(where it left the road is not known: {e})"),
        }
    }
    whole
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Along the made-up country's road: the whole time is driven, every frame has its row, the car
    /// keeps to the asphalt and hits nothing, and a second drive is the first in every figure but its cost.
    #[test]
    fn a_drive_along_a_road_is_told_and_told_again() {
        let once = || {
            let mut sim = crate::road_bricks_tests::in_world(crate::world_folders::country(), None);
            let m = crate::made::middle(crate::made::cell());
            sim.teleport_level(0, [m[0] - 960.0, m[1] + 1.75], 0.0, 30.0);
            let mut lines = Vec::new();
            let d = drive(&mut sim, &mut Autodrive::default(), 20.0, |l| lines.push(l));
            (d, lines)
        };
        let (d, lines) = once();
        assert_eq!(d.ended, None);
        assert!((20.0..20.1).contains(&d.seconds) && d.metres > 150.0, "{:.1} s, {:.0} m", d.seconds, d.metres);
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[2].contains("from its middle"), "{lines:?}");
        let rec = crate::incidents::parse(&d.rows).unwrap();
        assert!((1199..=1202).contains(&rec.rows.len()), "{} rows", rec.rows.len());
        assert!(rec.rows.iter().all(|r| r.road.is_some()));
        assert!(crate::incidents::impacts(&rec).is_empty());
        let (again, told) = once();
        let head = crate::recorder::csv_header();
        let cost = ["frame_ms", "phys_ms", "phys_ticks"].map(|c| head.split(',').position(|h| h.trim() == c).unwrap());
        let figures = |d: &Drive| -> Vec<String> {
            let row = |l: &str| l.split(',').enumerate().filter(|(i, _)| !cost.contains(i)).map(|(_, v)| v).collect::<Vec<_>>().join(",");
            d.rows.lines().map(row).collect()
        };
        assert!(figures(&again) == figures(&d));
        assert_eq!(told, lines);
    }

    /// Backed across the bridge onto its rail, the car hits it: the rows say so.
    #[test]
    fn a_rail_that_is_hit_is_told() {
        let mut sim = crate::road_bricks_tests::in_world(crate::world_folders::country(), None);
        let m = crate::made::middle(crate::made::cell());
        sim.teleport_level(0, [m[0] - 240.0, m[1]], std::f64::consts::FRAC_PI_2, 30.0);
        let d = drive(&mut sim, &mut Autodrive::new(None, None, true), 10.0, |_| {});
        assert_eq!(d.ended, None);
        let hits = crate::incidents::impacts(&crate::incidents::parse(&d.rows).unwrap());
        assert!(!hits.is_empty() && d.stood > 1.0, "{} hits, stood {:.1} s", hits.len(), d.stood);
    }

    /// A road the scene does not have ends the drive before it begins, and says which.
    #[test]
    fn a_road_that_is_not_there_ends_the_drive() {
        let mut sim = crate::road_bricks_tests::in_world(crate::world_folders::country(), None);
        let mut driver = Autodrive::new(Some("Nowhere Street".into()), None, false);
        let d = drive(&mut sim, &mut driver, 5.0, |_| {});
        assert_eq!((d.seconds, d.metres), (0.0, 0.0));
        assert!(d.ended.unwrap().contains("Nowhere Street"));
    }
}
