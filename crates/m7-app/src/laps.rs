//! A visit to the loop as a list of laps: splits, the live gap, the lap list and the
//! summary. Pure data; the HUD draws it.

use crate::courses::{tenths, Counts, Place};

/// How many of a visit's last laps the list on the right shows (design choice: fits the
/// right edge beside the readout without reaching the middle of the picture).
pub const LAP_LIST: usize = 8;

/// One lap of a visit.
#[derive(Clone, Debug, PartialEq)]
pub struct Lap {
    /// Its number in the visit, from 1.
    pub n: u32,
    /// The time on the clock without the penalties [s].
    pub driving: f64,
    pub counts: Counts,
    /// Stations missed whole: more than none is no time.
    pub skipped: u32,
    /// The lap's total (driving time plus the penalties so far) at each split point, as
    /// `Run::splits` takes them; `None` where it was missed.
    pub splits: Vec<Option<f64>>,
}

impl Lap {
    /// Driving time plus the penalties [s].
    pub fn total(&self) -> f64 {
        self.driving + self.counts.seconds()
    }

    /// A lap that counts for a time (no station missed whole).
    pub fn timed(&self) -> bool {
        self.skipped == 0
    }
}

/// What a visit came to.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    /// Laps driven, timed or not.
    pub laps: usize,
    /// The best timed lap: its number and total [s].
    pub best: Option<(u32, f64)>,
    /// The mean total of the timed laps [s].
    pub average: Option<f64>,
    /// The penalties of all the laps.
    pub counts: Counts,
}

/// The laps of one visit to a place in one car.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub place: Place,
    pub car: String,
    pub laps: Vec<Lap>,
    /// How many laps the last summary taken covered.
    summarised: usize,
}

impl Session {
    pub fn new(place: Place, car: &str) -> Session {
        Session {
            place,
            car: car.to_string(),
            laps: Vec::new(),
            summarised: 0,
        }
    }

    pub fn push(&mut self, lap: Lap) {
        self.laps.push(lap);
    }

    /// Index of the best timed lap: the lowest total in tenths, as the clock shows it, the
    /// first on a tie.
    fn best_index(&self) -> Option<usize> {
        let mut at: Option<usize> = None;
        for (i, l) in self.laps.iter().enumerate() {
            if l.timed() && at.is_none_or(|b| tenths(l.total()) < tenths(self.laps[b].total())) {
                at = Some(i);
            }
        }
        at
    }

    /// The visit's best timed lap.
    pub fn best(&self) -> Option<&Lap> {
        self.best_index().map(|i| &self.laps[i])
    }

    /// How far ahead (negative) or behind (positive) the visit's best lap this lap is
    /// [s], at the last split both have. The splits are totals, as the clock and the best
    /// lap it is measured against: a cone down before the split is in the gap, so the gap
    /// at the line is the difference of the two laps' totals.
    pub fn gap(&self, now: &[Option<f64>]) -> Option<f64> {
        let best = self.best()?;
        (0..now.len().min(best.splits.len()))
            .rev()
            .find_map(|i| Some(now[i]? - best.splits[i]?))
    }

    /// The lap list, at most `LAP_LIST` rows: number, total if timed, and whether it is
    /// the visit's best. The last laps; when the visit's best is older than those, it
    /// heads the list in place of the oldest of them, so the best is always in it.
    pub fn list(&self) -> Vec<(u32, Option<f64>, bool)> {
        let best = self.best_index();
        let row = |i: usize| {
            let l = &self.laps[i];
            (l.n, l.timed().then(|| l.total()), best == Some(i))
        };
        let from = self.laps.len().saturating_sub(LAP_LIST);
        match best {
            Some(b) if b < from => std::iter::once(b)
                .chain(from + 1..self.laps.len())
                .map(row)
                .collect(),
            _ => (from..self.laps.len()).map(row).collect(),
        }
    }

    /// The visit so far; `None` with no laps.
    pub fn summary(&self) -> Option<Summary> {
        if self.laps.is_empty() {
            return None;
        }
        let timed: Vec<f64> = self
            .laps
            .iter()
            .filter(|l| l.timed())
            .map(|l| l.total())
            .collect();
        let mut counts = Counts::default();
        for l in &self.laps {
            counts.add(l.counts);
        }
        Some(Summary {
            laps: self.laps.len(),
            best: self.best().map(|l| (l.n, l.total())),
            average: (!timed.is_empty()).then(|| timed.iter().sum::<f64>() / timed.len() as f64),
            counts,
        })
    }

    /// The summary, once for each batch of new laps: `None` when nothing was driven since
    /// the last one taken.
    pub fn take_summary(&mut self) -> Option<Summary> {
        if self.laps.len() <= self.summarised {
            return None;
        }
        self.summarised = self.laps.len();
        self.summary()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::courses::{Counts, Place};

    fn lap(n: u32, driving: f64, skipped: u32, splits: Vec<Option<f64>>) -> Lap {
        Lap {
            n,
            driving,
            counts: Counts::default(),
            skipped,
            splits,
        }
    }

    #[test]
    fn the_gap_uses_the_last_common_split() {
        let mut s = Session::new(Place::Circuit, "roadster");
        s.push(Lap {
            n: 1,
            driving: 40.0,
            counts: Counts::default(),
            skipped: 0,
            splits: vec![Some(10.0), Some(20.0), None, Some(40.0)],
        });
        assert!((s.gap(&[Some(9.5), Some(20.6)]).unwrap() - 0.6).abs() < 1e-9);
        assert!((s.gap(&[Some(9.5)]).unwrap() + 0.5).abs() < 1e-9);
        assert_eq!(s.gap(&[None]), None);
        assert_eq!(s.gap(&[]), None);
        // A split the best lap lacks is skipped over.
        assert!((s.gap(&[Some(9.0), Some(21.0), Some(30.0)]).unwrap() - 1.0).abs() < 1e-9);
        assert_eq!(
            Session::new(Place::Circuit, "roadster").gap(&[Some(1.0)]),
            None
        );
        // The splits are totals (`Run::splits`: the penalties so far are in them), so
        // a cone before the split shows in the gap: 0.5 s quicker on the road and one
        // cone (2 s) down is 1.5 s behind.
        let cone = crate::courses::CONE_S;
        assert!((s.gap(&[Some(9.5 + cone)]).unwrap() - 1.5).abs() < 1e-9);
    }

    #[test]
    fn the_lap_list_keeps_eight_and_stars_the_best() {
        let mut s = Session::new(Place::Circuit, "roadster");
        for n in 1..=10u32 {
            // Lap 5 is the fastest; lap 9 misses a station (no time, even if fast).
            let (d, skip) = match n {
                5 => (50.0, 0),
                9 => (40.0, 1),
                _ => (60.0 + n as f64, 0),
            };
            s.push(lap(n, d, skip, vec![]));
        }
        let list = s.list();
        assert_eq!(list.len(), LAP_LIST);
        assert_eq!(
            list.iter().map(|l| l.0).collect::<Vec<_>>(),
            (3..=10).collect::<Vec<_>>()
        );
        assert_eq!(list.iter().filter(|l| l.2).count(), 1);
        assert_eq!(list.iter().find(|l| l.2).unwrap().0, 5);
        assert_eq!(list.iter().find(|l| l.0 == 9).unwrap().1, None);
        assert_eq!(list.iter().find(|l| l.0 == 5).unwrap().1, Some(50.0));
        // The visit's best is older than the window: it heads the list, starred, in
        // place of the oldest row.
        let mut s = Session::new(Place::Circuit, "roadster");
        s.push(lap(1, 30.0, 0, vec![]));
        for n in 2..=10u32 {
            s.push(lap(n, 60.0, 0, vec![]));
        }
        let list = s.list();
        assert_eq!(list.len(), LAP_LIST);
        assert_eq!(list[0], (1, Some(30.0), true));
        assert_eq!(
            list[1..].iter().map(|l| l.0).collect::<Vec<_>>(),
            (4..=10).collect::<Vec<_>>()
        );
        assert_eq!(list.iter().filter(|l| l.2).count(), 1);
        // A tie: the first is the best.
        let mut s = Session::new(Place::Circuit, "roadster");
        s.push(lap(1, 60.0, 0, vec![]));
        s.push(lap(2, 60.0, 0, vec![]));
        assert_eq!(s.best().unwrap().n, 1);
        // A tie as the clock shows it (both read 1:00.0): still the first.
        s.push(lap(3, 59.96, 0, vec![]));
        assert_eq!(s.best().unwrap().n, 1);
        s.push(lap(4, 59.9, 0, vec![]));
        assert_eq!(s.best().unwrap().n, 4);
    }

    #[test]
    fn the_summary_adds_the_visit_up() {
        let mut s = Session::new(Place::Circuit, "roadster");
        assert_eq!(s.summary(), None);
        assert_eq!(s.take_summary(), None);
        let mut l1 = lap(1, 61.2, 0, vec![]);
        l1.counts = Counts {
            cones: 1,
            missed: 0,
            over: 0,
            resets: 0,
        }; // total 63.2
        s.push(l1);
        s.push(lap(2, 59.0, 0, vec![]));
        let mut l3 = lap(3, 30.0, 1, vec![]);
        l3.counts = Counts {
            cones: 0,
            missed: 1,
            over: 0,
            resets: 0,
        };
        s.push(l3);
        s.push(lap(4, 60.0, 0, vec![]));
        let sum = s.summary().unwrap();
        assert_eq!(sum.laps, 4);
        assert_eq!(sum.best, Some((2, 59.0)));
        assert!((sum.average.unwrap() - (63.2 + 59.0 + 60.0) / 3.0).abs() < 1e-9);
        assert_eq!(
            sum.counts,
            Counts {
                cones: 1,
                missed: 1,
                over: 0,
                resets: 0,
            }
        );
        assert_eq!(s.take_summary(), Some(sum));
        assert_eq!(s.take_summary(), None);
        s.push(lap(5, 58.0, 0, vec![]));
        let again = s.take_summary().unwrap();
        assert_eq!(again.laps, 5);
        assert_eq!(again.best, Some((5, 58.0)));
        assert_eq!(s.take_summary(), None);
        // Only no-time laps: a summary without best or average.
        let mut s = Session::new(Place::Circuit, "roadster");
        s.push(lap(1, 30.0, 2, vec![]));
        let sum = s.summary().unwrap();
        assert_eq!((sum.laps, sum.best, sum.average), (1, None, None));
    }
}
