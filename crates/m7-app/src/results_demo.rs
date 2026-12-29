//! `--results-demo WHICH` (tool runs, for pictures): fills the run state so a screenshot
//! shows the run HUD in one of its states without driving a run: the yard's finish card
//! in its four verdicts, a run under way with its pop-ups, the loop with its lap card and
//! lap list, the visit's summary, the name prompt, and the quit card ("Quit 7m?"). The cards and the session
//! are made by the same code a real run goes through (`course_run::take_events`,
//! `end_visit`), from invented times; nothing is saved (tool runs never persist). The
//! ages are pinned (`RunHud::pinned`) so every card is shown whole.

use crate::course_run::{self, HudEvent, Runs};
use crate::courses::{Best, Counts, Entrant, Event, Penalty, Phase, Place, Run};
use crate::run_hud::RunHud;
use bevy::prelude::*;

/// What to stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Demo {
    /// The yard, finished with penalties, slower than the car's best.
    Yard,
    /// The yard, a clean run and the car's new best.
    YardClean,
    /// The yard, a new record.
    YardRecord,
    /// The yard, a challenge missed whole: no time.
    YardNoTime,
    /// The yard, a run under way with penalties and their pop-ups.
    YardRunning,
    /// The loop, the sixth lap just begun: the fifth's lap card, the lap list, the
    /// pop-up of the reset the fifth took just before the line.
    Loop,
    /// The loop, the visit's summary.
    Summary,
    /// "Who's driving?" open on "ANNA".
    Prompt,
    /// "Quit 7m?", the card Esc opens with nothing else open (`esc`): nothing of a run.
    Quit,
}

/// The values `--results-demo` takes.
pub const NAMES: [&str; 9] = [
    "yard",
    "yard-clean",
    "yard-record",
    "yard-no-time",
    "yard-running",
    "loop",
    "summary",
    "prompt",
    "quit",
];

pub fn parse(s: &str) -> Option<Demo> {
    const ALL: [Demo; 9] = [
        Demo::Yard,
        Demo::YardClean,
        Demo::YardRecord,
        Demo::YardNoTime,
        Demo::YardRunning,
        Demo::Loop,
        Demo::Summary,
        Demo::Prompt,
        Demo::Quit,
    ];
    NAMES.iter().position(|n| *n == s).map(|i| ALL[i])
}

/// The pinned ages [s]: a pop-up mid-float, a card shown whole.
const AGES: (f64, f64) = (0.4, 99.0);

fn best(total: f64, name: &str, date: &str) -> Best {
    Best {
        total: Some(total),
        driving: Some(total),
        counts: Some(Counts::default()),
        name: Some(name.into()),
        date: Some(date.into()),
        furthest: 0,
    }
}

fn anna() -> Entrant {
    Entrant {
        name: Some("Anna".into()),
    }
}

/// What a demo staged: the run to hold (each frame, so the standing car cannot change
/// it; `None`: the run is left as the place has it), the clock it shows if it is
/// running [s], and what the HUD shows.
pub struct Staged {
    pub run: Option<(usize, Run)>,
    pub elapsed: f64,
    pub events: Vec<HudEvent>,
}

/// Stages `demo` in `runs` (its courses known) for the car `car`: the bests, the visit
/// and the run; what to show comes back.
pub fn stage(runs: &mut Runs, demo: Demo, car: &str) -> Staged {
    // (The run as the place has it, for the demos that do not hold one.)
    let standing = runs.run.clone();
    runs.hud.clear();
    runs.session = None;
    runs.bests = Default::default();
    let place = match demo {
        Demo::Loop | Demo::Summary => Place::Circuit,
        _ => Place::Yard,
    };
    let Some(k) = runs.courses.iter().position(|c| c.place == place) else {
        return Staged {
            run: None,
            elapsed: 0.0,
            events: Vec::new(),
        };
    };
    let mut seed = |car: &str, b: Best| {
        runs.bests
            .rows
            .insert((place.key().to_string(), car.to_string()), b);
    };
    // Another car holds the record, so both lines show.
    let other = crate::cars::CarKind::all()
        .filter(|k| !k.is_original())
        .map(|k| k.key())
        .find(|k| *k != car)
        .unwrap_or("another");
    let mut elapsed = 0.0;
    runs.run = Some((k, Run::armed(&runs.courses[k], anna())));
    match demo {
        // (The prompt opens over the run as it stands in the box: nothing staged.)
        Demo::Prompt | Demo::Quit => {}
        Demo::Yard | Demo::YardClean | Demo::YardRecord | Demo::YardNoTime => {
            seed(car, best(107.3, "Anna", "2026-12-17"));
            seed(other, best(99.0, "Anna", "2026-12-12"));
            let (time, counts, skipped) = match demo {
                Demo::Yard => (
                    76.8,
                    Counts {
                        cones: 0,
                        missed: 3,
                        over: 1,
                        resets: 0,
                        road_resets: 0,
                    },
                    0,
                ),
                Demo::YardClean => (104.6, Counts::default(), 0),
                Demo::YardRecord => (
                    94.4,
                    Counts {
                        cones: 1,
                        missed: 0,
                        over: 0,
                        resets: 0,
                        road_resets: 0,
                    },
                    0,
                ),
                _ => (
                    58.2,
                    Counts {
                        cones: 0,
                        missed: 2,
                        over: 0,
                        resets: 0,
                        road_resets: 0,
                    },
                    1,
                ),
            };
            let finished = Event::Finished {
                time,
                penalties: counts.seconds(),
                skipped,
                counts,
            };
            course_run::take_events(runs, vec![Event::Started, finished], car);
            let run = &mut runs.run.as_mut().unwrap().1;
            run.phase = Phase::Done;
            run.result = Some((time, counts.seconds()));
            (run.cones_hit, run.missed, run.over, run.resets) =
                (counts.cones, counts.missed, counts.over, counts.resets);
        }
        Demo::YardRunning => {
            seed(car, best(107.3, "Anna", "2026-12-17"));
            seed(other, best(99.0, "Anna", "2026-12-12"));
            course_run::take_events(
                runs,
                vec![
                    Event::Started,
                    Event::Penalty(Penalty::Cone),
                    Event::Penalty(Penalty::Missed(1)),
                ],
                car,
            );
            let run = &mut runs.run.as_mut().unwrap().1;
            run.phase = Phase::Running;
            (run.cones_hit, run.missed, run.step) = (2, 1, 4);
            elapsed = 52.4;
        }
        Demo::Loop | Demo::Summary => {
            seed(car, best(58.9, "Anna", "2026-12-15"));
            seed(other, best(55.2, "Bo", "2026-12-12"));
            course_run::take_events(runs, vec![Event::Started], car);
            let n = runs.courses[k].steps.len();
            // (The Scrub Loop has no cones: its penalties are lines passed wide and
            // resets.)
            let reset = Counts {
                resets: 1,
                ..Counts::default()
            };
            // Five laps: the second with a reset; the fifth, a reset too, the visit's
            // best (61.2 s with its 5 s, against the fourth's 61.8 s).
            let laps = [
                (63.4, Counts::default()),
                (56.9, reset),
                (62.5, Counts::default()),
                (61.8, Counts::default()),
                (56.2, reset),
            ];
            let mut card = None;
            for (i, (time, counts)) in laps.into_iter().enumerate() {
                let total = time + counts.seconds();
                runs.run.as_mut().unwrap().1.last_splits =
                    (1..=n).map(|s| Some(total * s as f64 / n as f64)).collect();
                let finished = Event::Finished {
                    time,
                    penalties: counts.seconds(),
                    skipped: 0,
                    counts,
                };
                course_run::take_events(runs, vec![finished, Event::Started], car);
                if i == 4 {
                    card = runs.hud.pop();
                }
            }
            runs.hud.clear();
            if demo == Demo::Summary {
                // (The visit left; the run is the place's as it stands, not held.)
                course_run::end_visit(runs);
            } else {
                // The sixth lap just begun (the lap card lives `LAP_CARD_S`): the fifth's
                // card up, and the pop-up of its reset, just before the line (the pop-up
                // pinned 0.4 s old). No split yet: no gap.
                runs.hud.extend(card);
                runs.hud.push(HudEvent::Penalty(Penalty::Reset));
                let run = &mut runs.run.as_mut().unwrap().1;
                run.phase = Phase::Running;
                (run.lap, run.resets, run.step) = (5, 0, 0);
                run.splits = vec![None; n];
                elapsed = 0.3;
            }
        }
    }
    let held = !matches!(demo, Demo::Prompt | Demo::Quit | Demo::Summary);
    if !held {
        runs.run = standing;
    }
    Staged {
        run: runs.run.clone().filter(|_| held),
        elapsed,
        events: std::mem::take(&mut runs.hud),
    }
}

/// Adds the demo to the app: staged once the courses are known, then held every frame.
pub fn install(app: &mut App, demo: Demo) {
    let mut staged: Option<Staged> = None;
    app.add_systems(
        Update,
        (move |mut runs: ResMut<Runs>,
               mut hud: ResMut<RunHud>,
               sim: Res<crate::SimRes>,
               mut prompt: ResMut<crate::name_prompt::NamePrompt>,
               mut quit: ResMut<crate::esc::QuitCard>,
               mut flags: ResMut<crate::UiFlags>| {
            if demo == Demo::Quit {
                // (once: Esc or Stay would close it in a game; a picture run has neither)
                if staged.is_none() {
                    staged = Some(Staged {
                        run: None,
                        elapsed: 0.0,
                        events: Vec::new(),
                    });
                    quit.open(&mut flags);
                }
                return;
            }
            if runs.courses.is_empty() {
                return;
            }
            let now = sim.0.ticks as f64 * crate::sim::DT;
            let first = staged.is_none();
            if demo == Demo::Prompt {
                // As in the game: once the car stands ready in the box.
                let ready = |r: &(usize, Run)| r.1.phase == Phase::Ready;
                if first && runs.run.as_ref().is_some_and(ready) {
                    staged = Some(stage(&mut runs, demo, sim.0.cars[0].kind.key()));
                    prompt.open(Place::Yard, Some("ANNA".into()), &mut flags);
                }
                return;
            }
            let s = staged.get_or_insert_with(|| stage(&mut runs, demo, sim.0.cars[0].kind.key()));
            runs.hud.clear();
            if let Some((k, mut run)) = s.run.clone() {
                run.now = now;
                run.t0 = now - s.elapsed;
                // (The place's cones out, as after a start: `course_run::sync_cones`.)
                run.arming = first.then_some(now);
                runs.run = Some((k, run));
            }
            if first {
                hud.pinned = Some(AGES);
                hud.take(std::mem::take(&mut s.events), 0.0);
            }
        })
        .in_set(crate::Stage::Physics)
        .after(course_run::update_runs),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::results::CardLine;

    #[test]
    fn the_names_parse() {
        assert_eq!(parse("yard"), Some(Demo::Yard));
        assert_eq!(parse("loop"), Some(Demo::Loop));
        assert_eq!(parse("prompt"), Some(Demo::Prompt));
        assert_eq!(parse("quit"), Some(Demo::Quit));
        assert_eq!(parse("nope"), None);
        let all: Vec<Demo> = NAMES.iter().map(|n| parse(n).unwrap()).collect();
        for (i, d) in all.iter().enumerate() {
            assert!(!all[i + 1..].contains(d), "{d:?} twice");
        }
    }

    fn staged(demo: Demo) -> (Runs, Staged) {
        let mut r = Runs::for_tests();
        r.courses = crate::courses::courses(0);
        let s = stage(&mut r, demo, "piera");
        (r, s)
    }

    fn lefts(card: &[CardLine]) -> Vec<&str> {
        card.iter().map(|l| l.left.as_str()).collect()
    }

    /// Each demo shows what its name says, made by the run's own code.
    #[test]
    fn the_demos_stage_what_they_say() {
        let finish = |demo| {
            let (r, s) = staged(demo);
            assert_eq!(s.run.as_ref().unwrap().1.phase, Phase::Done, "{demo:?}");
            assert_eq!(r.courses[s.run.as_ref().unwrap().0].place, Place::Yard);
            let [HudEvent::Finish(card)] = &s.events[..] else {
                panic!("{demo:?}: {:?}", s.events)
            };
            (r, card.clone())
        };
        let (r, card) = finish(Demo::Yard);
        let l = lefts(&card);
        assert!(
            l.contains(&"3 gates missed") && l.contains(&"1 over the line"),
            "{l:?}"
        );
        assert!(l.contains(&"+2.5 s off the car best"), "{l:?}");
        let total = card.iter().find(|l| l.left == "total").unwrap();
        assert_eq!(
            (total.right_at(1.0).as_str(), total.badge),
            ("1:49.8", None)
        );
        // The readout's lines are the spec's.
        let ro = course_run::readout(&r, "piera", None, false).unwrap();
        assert_eq!(ro.clock, "1:49.8");
        assert_eq!(
            ro.car_best.as_deref(),
            Some("car best  1:47.3 · Anna · la Piera · 17 Dec")
        );
        assert_eq!(
            ro.record.as_deref(),
            Some("record    1:39.0 · Anna · il Camoscio · 12 Dec")
        );
        let (_, card) = finish(Demo::YardClean);
        let total = card.iter().find(|l| l.left == "total").unwrap();
        assert_eq!(total.badge, Some("CLEAN RUN"));
        assert!(lefts(&card).contains(&"NEW BEST!"));
        let (r, card) = finish(Demo::YardRecord);
        assert!(lefts(&card).contains(&"NEW YARD RECORD!"));
        assert_eq!(r.bests.record(Place::Yard).unwrap().0, "piera");
        let (r, card) = finish(Demo::YardNoTime);
        assert!(lefts(&card).contains(&"NO TIME: 1 CHALLENGE MISSED"));
        assert!(!lefts(&card).contains(&"total"));
        assert_eq!(r.bests.get(Place::Yard, "piera").total, Some(107.3));
        // Under way in the yard: the total with its counts, two pop-ups.
        let (mut r, s) = staged(Demo::YardRunning);
        assert_eq!(s.events.len(), 2);
        assert!(s.events.iter().all(|e| matches!(e, HudEvent::Penalty(_))));
        let run = &mut r.run.as_mut().unwrap().1;
        (run.t0, run.now) = (0.0, s.elapsed);
        let ro = course_run::readout(&r, "piera", None, false).unwrap();
        assert_eq!(
            (ro.clock.as_str(), ro.counts.as_str()),
            ("1:06.4", "cones 2 · gates 1")
        );
        // The loop: five laps, the sixth just begun; the fifth the best and on the card
        // (the lap just finished), its reset's pop-up.
        let (r, s) = staged(Demo::Loop);
        let session = r.session.as_ref().unwrap();
        assert_eq!(session.laps.len(), 5);
        assert_eq!(session.best().unwrap().n, 5);
        let [HudEvent::Lap(card), HudEvent::Penalty(Penalty::Reset)] = &s.events[..] else {
            panic!("{:?}", s.events)
        };
        assert_eq!(
            lefts(card),
            vec!["LAP 5", "driving 0:56.2 · resets 1 +5 s", "BEST LAP"]
        );
        assert_eq!(card[2].right_at(1.0), "−0.6 s");
        let ro = course_run::readout(&r, "piera", None, false).unwrap();
        assert_eq!(ro.lap, Some(6));
        assert!(s.elapsed < crate::run_hud::LAP_CARD_S, "the card still up");
        assert_eq!((ro.gap, ro.counts.as_str()), (None, ""));
        // The summary: the visit ended, its card.
        let (r, s) = staged(Demo::Summary);
        assert!(r.session.is_none());
        let [HudEvent::Summary(card)] = &s.events[..] else {
            panic!("{:?}", s.events)
        };
        assert_eq!(card[0].left, "SCRUB LOOP — 5 LAPS");
        assert!(s.run.is_none(), "the run is the place's own");
        // The prompt: nothing of a run.
        let (r, s) = staged(Demo::Prompt);
        assert!(s.events.is_empty() && s.run.is_none() && r.session.is_none());
        // The quit card: nothing of a run either.
        let (r, s) = staged(Demo::Quit);
        assert!(s.events.is_empty() && s.run.is_none() && r.session.is_none());
    }
}
