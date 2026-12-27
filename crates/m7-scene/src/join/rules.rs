//! What the join does otherwise than by default in some areas: data, read from one file
//! (`assets/scene-rules.ron`, built into the game) when a brick is joined. No area is named in the code.

use super::plan::{bounds, inside, P2};
use m7_cells::s2cell::xyz_of_latlon;
use m7_cells::s2frame::S2Frame;
use serde::Deserialize;
use std::sync::LazyLock;

/// The game's file.
const FILE: &str = include_str!("../../../../assets/scene-rules.ron");

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub areas: Vec<Area>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Area {
    pub name: String,
    /// Latitude and longitude [deg] of its corners in turn.
    pub outline: Vec<(f64, f64)>,
    /// The houses of a town's blocks that the map leaves out are made from the lidar.
    #[serde(default)]
    pub houses_from_lidar: bool,
}

impl Rules {
    pub fn of(text: &str) -> Result<Rules, String> {
        let r: Rules = ron::from_str(text).map_err(|e| e.to_string())?;
        match r.areas.iter().find(|a| a.outline.len() < 3) {
            Some(a) => Err(format!("{}: an outline has three corners or more", a.name)),
            None => Ok(r),
        }
    }

    /// Those of the game.
    pub fn game() -> &'static Rules {
        static GAME: LazyLock<Rules> = LazyLock::new(|| Rules::of(FILE).expect("assets/scene-rules.ron"));
        &GAME
    }

    /// Whether a place of `frame` lies in an area that has `on`; None: no such area reaches into `b`.
    pub(super) fn within(&self, frame: &S2Frame, b: [f64; 4], on: fn(&Area) -> bool) -> Option<impl Fn(P2) -> bool + use<>> {
        let ring = |a: &Area| a.outline.iter().map(|&(lat, lon)| frame.local_of(xyz_of_latlon(lat, lon))).collect::<Vec<P2>>();
        let meets = |r: &Vec<P2>| {
            let o = bounds(r);
            o[0] <= b[1] && o[1] >= b[0] && o[2] <= b[3] && o[3] >= b[2]
        };
        let rings: Vec<Vec<P2>> = self.areas.iter().filter(|a| on(a)).map(ring).filter(meets).collect();
        (!rings.is_empty()).then(|| move |p: P2| rings.iter().any(|r| inside(r, p)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_games_rules_are_read() {
        assert!(Rules::game().areas.iter().all(|a| !a.name.is_empty() && a.outline.len() >= 3));
    }

    #[test]
    fn a_rule_that_is_not_known_is_refused() {
        assert!(Rules::of("(areas: [(name: \"a\", outline: [(1.0, 2.0), (1.0, 3.0), (2.0, 3.0)], colour: true)])").is_err());
        assert!(Rules::of("(areas: [(name: \"a\", outline: [(1.0, 2.0)])])").is_err());
    }
}
