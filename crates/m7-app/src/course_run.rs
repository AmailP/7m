//! The timed run on the circuit and in the yard, on the Bevy side: watches the car after
//! each physics step (`courses::Run`), shows the readout in the HUD's top bar, keeps the
//! best times (`courses::Bests`, saved in game runs only), and restarts a run on its key.
//!
//! Held outside the physics: it reads the car and the cones and never writes them, except
//! on the restart key (which puts the car at the run's start and stands the cones up, as
//! the back-to-start key does). The clock is sim time, so it holds still while paused or
//! replaying, and a rewind cannot leave a run with a wrong time.

use crate::courses::{self, Course, Event, Obs, Phase, Place, Run};
use crate::hud::{RunPanel, RunText};
use crate::SimRes;
use bevy::prelude::*;

pub struct CourseRunPlugin {
    /// Load and save the best times (game runs; not tool runs).
    pub persist: bool,
}

impl Plugin for CourseRunPlugin {
    fn build(&self, app: &mut App) {
        let bests = if self.persist {
            courses::Bests::load(&courses::Bests::file())
        } else {
            courses::Bests::default()
        };
        app.insert_resource(Runs {
            courses: Vec::new(),
            run: None,
            bests,
            persist: self.persist,
            last_tick: None,
            note: None,
        })
        .init_resource::<RestartAsk>()
        .add_systems(
            Update,
            update_runs
                .in_set(crate::Stage::Physics)
                .after(crate::step_physics),
        )
        .add_systems(Update, show_run.in_set(crate::Stage::Hud));
    }
}

/// The restart key was pressed (set by `input`, taken here).
#[derive(Resource, Default)]
pub struct RestartAsk(pub bool);

#[derive(Resource)]
pub struct Runs {
    pub courses: Vec<Course>,
    /// The run in the place the car is in.
    pub run: Option<(usize, Run)>,
    pub bests: courses::Bests,
    pub persist: bool,
    last_tick: Option<(u64, u32, u32, u32)>,
    /// A line shown for a while after a lap or a run ends: (text, until sim time).
    note: Option<(String, f64)>,
}

#[cfg(test)]
impl Runs {
    /// An empty set, not saving (tests).
    pub fn for_tests() -> Runs {
        Runs {
            courses: Vec::new(),
            run: None,
            bests: courses::Bests::default(),
            persist: false,
            last_tick: None,
            note: None,
        }
    }
}

/// What the run sees of the car now.
pub fn observe(sim: &crate::sim::Sim) -> Obs {
    let pose = sim.car.chassis_pose();
    let f = pose.rotation * m7_physics::nalgebra::Vector3::x();
    let h = f.x.hypot(f.z).max(1e-9);
    let fwd = [f.x / h, f.z / h];
    let nose_x = sim
        .kind
        .shape()
        .pieces
        .iter()
        .map(|p| p.1)
        .fold(f64::MIN, f64::max);
    let p = [pose.translation.x, pose.translation.z];
    let v = sim.car.velocity();
    Obs {
        t: sim.ticks as f64 * crate::sim::DT,
        cg: p,
        nose: [p[0] + fwd[0] * nose_x, p[1] + fwd[1] * nose_x],
        fwd,
        speed: v.x.hypot(v.z),
    }
}

/// The course's cones as the run sees them: moved from the spot [m], axis up component.
pub fn cone_states(sim: &crate::sim::Sim, c: &Course) -> Vec<(f64, f64)> {
    c.cones
        .iter()
        .enumerate()
        .map(|(k, spot)| match sim.cones.get(c.cone_offset + k) {
            Some(cone) => {
                let moved = (cone.x.x - spot[0]).hypot(cone.x.z - spot[1]);
                let up = (cone.q * m7_physics::nalgebra::Vector3::y()).y;
                (moved, up)
            }
            None => (0.0, 1.0),
        })
        .collect()
}

/// One update after the physics (or a restart): pure apart from the resource.
pub fn step(runs: &mut Runs, sim: &mut crate::sim::Sim, restart: bool) {
    if sim.road.is_some() {
        runs.run = None;
        return;
    }
    if runs.courses.is_empty() {
        runs.courses = courses::courses(sim.layout.lot_cones);
    }
    let o = observe(sim);
    if restart {
        let k = runs
            .run
            .as_ref()
            .map(|r| r.0)
            .or_else(|| runs.courses.iter().position(|c| c.holds(o.cg)));
        if let Some(k) = k {
            let (p, yaw) = runs.courses[k].home;
            sim.teleport(p, yaw);
            sim.reset_cones();
            let n = runs.courses[k].cones.len();
            runs.run = Some((k, Run::new(runs.courses[k].place, n)));
            runs.note = None;
            runs.last_tick = None;
        }
        return;
    }
    // New physics only (paused, replaying, frozen: nothing to see).
    let key = (sim.ticks, sim.resets, sim.car_gen, sim.scene_gen);
    if runs.last_tick.is_some_and(|l| l.0 == key.0) {
        return;
    }
    // A teleport, a reset or a new car ends the run (the restart key starts a new one).
    let jumped = runs
        .last_tick
        .is_some_and(|l| l.1 != key.1 || l.2 != key.2 || l.3 != key.3);
    runs.last_tick = Some(key);
    let here = runs.courses.iter().position(|c| c.holds(o.cg));
    if jumped || here != runs.run.as_ref().map(|r| r.0) {
        // Out of a place (its furthest station is kept in the bests), or a new one: a
        // fresh run.
        runs.note = None;
        runs.run = here.map(|k| {
            (
                k,
                Run::new(runs.courses[k].place, runs.courses[k].cones.len()),
            )
        });
    }
    let Some((k, run)) = runs.run.as_mut() else {
        return;
    };
    let course = &runs.courses[*k];
    let cones = cone_states(sim, course);
    let car = sim.kind.key();
    for e in run.update(course, o, &cones) {
        match e {
            Event::Finished { time, penalties } => {
                let total = time + penalties;
                let best = runs.bests.get(course.place, car).0;
                let record = best.is_none_or(|b| total < b);
                let changed = runs
                    .bests
                    .note(course.place, car, Some(total), run.furthest);
                let what = if course.laps { "LAP" } else { "FINISH" };
                let tag = if record { "  BEST" } else { "" };
                runs.note = Some((
                    format!(
                        "{what} {}  (+{:.0} s){tag}",
                        courses::clock_text(total),
                        penalties
                    ),
                    o.t + 6.0,
                ));
                if changed && runs.persist {
                    if let Err(e) = runs.bests.save(&courses::Bests::file()) {
                        warn!("{e}");
                    }
                }
            }
            Event::Reached(st) => {
                if runs.bests.note(course.place, car, None, st) && runs.persist {
                    if let Err(e) = runs.bests.save(&courses::Bests::file()) {
                        warn!("{e}");
                    }
                }
            }
        }
    }
}

fn update_runs(
    mut runs: ResMut<Runs>,
    mut sim: ResMut<SimRes>,
    mut ask: ResMut<RestartAsk>,
    flags: Res<crate::UiFlags>,
) {
    let restart = std::mem::take(&mut ask.0) && !flags.paused && !flags.frozen;
    step(&mut runs, &mut sim.0, restart);
}

/// The readout's lines: place, clock and penalties, the next station, best and furthest.
pub fn readout(runs: &Runs, car: &str) -> Option<String> {
    let (k, run) = runs.run.as_ref()?;
    let c = &runs.courses[*k];
    let (best, furthest) = runs.bests.get(c.place, car);
    let mut lines = Vec::new();
    let clock = courses::clock_text(run.clock());
    let pen = run.penalties();
    let state = match run.phase {
        Phase::Idle => match c.place {
            Place::Circuit => format!("{:.2} km lap: cross the line to start", c.length / 1000.0),
            Place::Yard => "stop in the start box".to_string(),
        },
        Phase::Ready => "go when ready".to_string(),
        Phase::Running => format!("next: {}", run.next_label(c)),
        Phase::Done => "finished".to_string(),
    };
    let mut head = format!("{}   {clock}", c.place.label());
    if pen > 0.0 {
        head += &format!("  +{pen:.0} s");
    }
    if c.laps && run.lap > 0 {
        head += &format!("   lap {}", run.lap + 1);
    }
    lines.push(head);
    lines.push(state);
    if let Some((n, _)) = &runs.note {
        lines.push(n.clone());
    }
    let mut tail = Vec::new();
    if let Some(b) = best {
        tail.push(format!("best {}", courses::clock_text(b)));
    }
    if c.laps && furthest > 0 && best.is_none() {
        tail.push(format!(
            "furthest: {}",
            c.stations[furthest.min(c.stations.len() - 1)]
        ));
    }
    if !tail.is_empty() {
        lines.push(tail.join("   "));
    }
    Some(lines.join("\n"))
}

fn show_run(
    mut runs: ResMut<Runs>,
    sim: Res<SimRes>,
    rewind: Res<crate::telemetry::Rewind>,
    mut q_panel: Query<&mut Node, With<RunPanel>>,
    mut q_text: Query<&mut Text, With<RunText>>,
) {
    let now = sim.0.ticks as f64 * crate::sim::DT;
    if runs.note.as_ref().is_some_and(|n| now > n.1) {
        runs.note = None;
    }
    // (Not over a replay: the readout is the live run's.)
    let msg = if rewind.shown().is_none() {
        readout(&runs, sim.0.kind.key())
    } else {
        None
    };
    for mut node in &mut q_panel {
        let want = if msg.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
    if let Some(m) = msg {
        for mut t in &mut q_text {
            if t.0 != m {
                t.0 = m.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::courses::Phase;

    fn runs() -> Runs {
        Runs::for_tests()
    }

    #[test]
    fn restart_clears_a_run_and_a_teleport_ends_it() {
        let mut sim = crate::sim::Sim::new();
        let mut r = runs();
        // In the lot: no run.
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert!(r.run.is_none());
        // On the circuit: a run, waiting for the line.
        let c = crate::circuit::Circuit::new();
        let (p, yaw) = c.start("circuit-hill").unwrap();
        sim.teleport(p, yaw);
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        let (k, run) = r.run.as_mut().unwrap();
        assert_eq!(r.courses[*k].place, Place::Circuit);
        assert_eq!(run.phase, Phase::Idle);
        // Pretend it is under way, with a cone down and a gate missed.
        run.phase = Phase::Running;
        run.cones_hit = 1;
        run.missed = 1;
        let n = sim.layout.lot_cones;
        sim.cones[n].x.x += 3.0;
        // The restart: the car at the line, the cones up, a fresh run.
        step(&mut r, &mut sim, true);
        let (k, run) = r.run.as_ref().unwrap();
        assert_eq!(run.phase, Phase::Idle);
        assert_eq!(run.penalties(), 0.0);
        let home = r.courses[*k].home.0;
        let pose = sim.car.chassis_pose();
        assert!((pose.translation.x - home[0]).hypot(pose.translation.z - home[1]) < 0.5);
        assert!((sim.cones[n].x.x - sim.layout.cones[n][0]).abs() < 1e-9);
        // Driven a little, then teleported: the run starts again from nothing.
        for _ in 0..10 {
            sim.tick(&Default::default());
            step(&mut r, &mut sim, false);
        }
        r.run.as_mut().unwrap().1.phase = Phase::Running;
        sim.teleport(p, yaw);
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert_eq!(r.run.as_ref().unwrap().1.phase, Phase::Idle);
        // Back in the lot: no run.
        sim.reset_to_start();
        sim.tick(&Default::default());
        step(&mut r, &mut sim, false);
        assert!(r.run.is_none());
        // The readout follows the run.
        assert!(readout(&r, "roadster").is_none());
    }
}
