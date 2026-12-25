//! The course map's way to a place by its name: what can be gone to (`Spot`: the course's lines,
//! its ways in, its towns and streets, the scene's places) and which of them the words typed
//! mean (`best`), or the kilometre (`number`).

use crate::road_course::Resolved;
use std::collections::BTreeMap;

/// Where a spot is: along the course [m], or a point (x, z) with a way to look, if it has one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Where {
    Along(f64),
    At([f64; 2], Option<[f64; 2]>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub name: String,
    /// What it is, in a word ("split", "town").
    pub what: String,
    pub to: Where,
    /// Its name as it is matched (`fold`).
    folded: String,
}

impl Spot {
    pub fn new(name: &str, what: &str, to: Where) -> Spot {
        Spot {
            name: name.into(),
            what: what.into(),
            to,
            folded: fold(name),
        }
    }

    /// `Borgo Alto   finish, km 24.13`.
    pub fn line(&self) -> String {
        match self.to {
            Where::Along(m) => format!("{}   {}, km {:.2}", self.name, self.what, m / 1000.0),
            Where::At(..) => format!("{}   {}", self.name, self.what),
        }
    }
}

/// The most matches shown.
pub const SHOWN: usize = 6;

/// Words as they are compared: small letters without their accents, one space where there is
/// anything but letters and figures.
fn fold(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars().flat_map(char::to_lowercase) {
        let plain = match c {
            // (An accent written apart from its letter.)
            '\u{300}'..='\u{36f}' => continue,
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        };
        if plain != ' ' {
            out.push(plain);
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.trim_end().to_string()
}

/// The spots `words` may mean, the best first, `SHOWN` at most: the names that begin with them,
/// then those that have them inside, each in the list's order.
pub fn best(spots: &[Spot], words: &str) -> Vec<usize> {
    let q = fold(words);
    if q.is_empty() {
        return Vec::new();
    }
    let having = |f: &dyn Fn(&str) -> bool| -> Vec<usize> {
        let all = spots.iter().enumerate();
        all.filter(|(_, s)| f(&s.folded)).map(|(i, _)| i).collect()
    };
    let mut out = having(&|n| n.starts_with(&q));
    out.extend(having(&|n| !n.starts_with(&q) && n.contains(&q)));
    out.truncate(SHOWN);
    out
}

/// The kilometre `words` say, if they are one: `12.3`, `12,3`, `km 12.3`, `12.3 km`.
pub fn number(words: &str) -> Option<f64> {
    let w = words.trim().to_lowercase();
    let w = w.strip_prefix("km").unwrap_or(&w);
    let w = w.strip_suffix("km").unwrap_or(w).trim().replace(',', ".");
    let figure = w.starts_with(|c: char| c.is_ascii_digit() || c == '.');
    w.parse().ok().filter(|_| figure)
}

/// The course's own spots: its lines, its other ways in where they leave it, its towns where it
/// comes into them.
pub fn of_course(r: &Resolved) -> Vec<Spot> {
    let mut out = vec![Spot::new(&r.start.name, "start", Where::Along(0.0))];
    let split = |p: &crate::road_course::Point| Spot::new(&p.name, "split", Where::Along(p.m));
    out.extend(r.splits.iter().map(split));
    out.push(Spot::new(
        &r.finish.name,
        "finish",
        Where::Along(r.finish.m),
    ));
    for w in r.ins.iter().skip(1) {
        if let Some(p) = w.path.point(0.0) {
            let to = Where::At(p, Some(w.path.way(0.0)));
            out.push(Spot::new(&w.name, "way in", to));
        }
    }
    for (name, [from, _], _) in &r.towns {
        out.push(Spot::new(name, "town", Where::Along(from.max(0.0))));
    }
    out
}

/// The scene's named places: those its bricks list in the area that is open, or the scene's own.
pub fn of_scene(sim: &crate::sim::Sim) -> Vec<Spot> {
    let bricks = sim.world.as_ref();
    if let Some((w, list)) = bricks.and_then(|w| Some((w, crate::scene::places(w)?))) {
        let here =
            |p: &&m7_scene::places::Place| w.area_of(p.brick).is_none_or(|a| a.name == w.area);
        let spot = |p: &m7_scene::places::Place| {
            let at = crate::globe_jump::place_at(w, p);
            Spot::new(&p.name, &p.kind.replace('_', " "), Where::At(at, None))
        };
        return list.iter().filter(here).map(spot).collect();
    }
    let places = sim.roads().into_iter().flat_map(crate::sim::named_places);
    places
        .map(|p| Spot::new(&p.name, &p.kind.replace('_', " "), Where::At(p.p, None)))
        .collect()
}

/// The named streets met so far, each where the course first meets it in the ground read on this
/// visit: the way it is on (the main one first) and how far along that, in steps; and the spot.
pub type Met = BTreeMap<String, ((usize, usize), Where)>;

/// The street `name` is met at `to`, `at` in the course's order: kept if none before it is.
pub fn meet(met: &mut Met, name: &str, at: (usize, usize), to: Where) {
    let first = met.entry(name.to_string()).or_insert((at, to));
    if at < first.0 {
        *first = (at, to);
    }
}

pub fn of_streets(met: &Met) -> impl Iterator<Item = Spot> + '_ {
    met.iter().map(|(n, (_, to))| Spot::new(n, "street", *to))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::course_map::tests::resolved;

    fn spots(names: &[&str]) -> Vec<Spot> {
        let spot = |n: &&str| Spot::new(n, "split", Where::Along(0.0));
        names.iter().map(spot).collect()
    }

    /// Case, accents and marks do not matter; a name that begins with the words goes before one
    /// that has them inside, and the list's order holds otherwise.
    #[test]
    fn words_find_names() {
        let s = spots(&[
            "Contrada San Cosimo",
            "Sant'Ambrogio",
            "CEFALÙ",
            "Vecchia Cefalu",
            "San Biagio",
        ]);
        assert_eq!(best(&s, "cefalu"), [2, 3]);
        assert_eq!(best(&s, "Cefalù"), [2, 3]);
        assert_eq!(best(&s, "cefalu\u{300}"), [2, 3]);
        assert_eq!(best(&s, "san"), [1, 4, 0]);
        assert_eq!(best(&s, "sant ambr"), [1]);
        assert_eq!(best(&s, " SAN  cosimo "), [0]);
        assert_eq!(best(&s, "palermo"), Vec::<usize>::new());
        assert_eq!(best(&s, " - "), Vec::<usize>::new());
        let many = spots(&["Via"; 9]);
        assert_eq!(best(&many, "via").len(), SHOWN);
    }

    #[test]
    fn a_number_is_a_kilometre() {
        for (w, km) in [
            ("12.3", 12.3),
            (" 12,3 ", 12.3),
            ("km 7", 7.0),
            ("0.5 km", 0.5),
            (".5", 0.5),
        ] {
            assert_eq!(number(w), Some(km), "{w}");
        }
        for w in ["", "km", "-3", "inf", "nan", "3 via", "1.2.3", "1e"] {
            assert_eq!(number(w), None, "{w}");
        }
    }

    /// A street is where the course first meets it, whatever ground was read first.
    #[test]
    fn a_street_is_where_the_course_first_meets_it() {
        let mut met = Met::new();
        let far = Where::At([1.0, 2.0], None);
        meet(&mut met, "Via Lunga", (1, 0), far);
        meet(&mut met, "Via Lunga", (0, 40), Where::Along(800.0));
        meet(&mut met, "Via Lunga", (0, 12), Where::Along(240.0));
        meet(&mut met, "Via Lunga", (0, 13), Where::Along(260.0));
        let s: Vec<Spot> = of_streets(&met).collect();
        assert_eq!((s.len(), s[0].to), (1, Where::Along(240.0)));
    }

    /// Every line of the course, every other way in and every town of it is found by its name.
    #[test]
    fn the_courses_own_spots() {
        let r = resolved();
        let s = of_course(&r);
        assert_eq!(
            s.len(),
            2 + r.splits.len() + r.ins.len() - 1 + r.towns.len()
        );
        for (i, spot) in s.iter().enumerate() {
            let found = best(&s, &spot.name);
            assert!(found.iter().any(|k| s[*k].name == spot.name), "{i}");
            if let Where::Along(m) = spot.to {
                assert!((0.0..=r.length()).contains(&m), "{}", spot.name);
            }
        }
        assert_eq!(s[0].to, Where::Along(0.0));
    }
}
