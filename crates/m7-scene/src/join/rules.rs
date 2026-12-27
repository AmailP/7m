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

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Area {
    pub name: String,
    /// Latitude and longitude [deg] of its corners in turn.
    pub outline: Vec<(f64, f64)>,
    /// The houses of a town's blocks that the map leaves out are made from the lidar.
    #[serde(default)]
    pub houses_from_lidar: bool,
    /// Its houses stand in tight rows: a long wall has a front every 6 to 10 m.
    #[serde(default)]
    pub houses_in_rows: bool,
    /// Its houses are drawn taller than the lidar shows them, by none, one or two storeys.
    #[serde(default)]
    pub houses_raised: bool,
    /// Its houses have balconies on the walls that face this compass bearing [deg], as towards a sea.
    #[serde(default)]
    pub balconies_facing: Option<f64>,
    /// Its houses have ochre, tan and buff walls and weathered tiles.
    #[serde(default)]
    pub ochre_houses: bool,
}

impl Area {
    /// The way its balconies face, in `frame` (x, z; of length 1).
    pub(super) fn balconies(&self, frame: &S2Frame) -> Option<P2> {
        let (sin, cos) = self.balconies_facing?.to_radians().sin_cos();
        let (lat, lon) = self.outline[0];
        let [a, b] = [lat, lat + 0.001].map(|lat| frame.local_of(xyz_of_latlon(lat, lon)));
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        let north = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let east = [-north[1], north[0]];
        Some([0, 1].map(|k| cos * north[k] + sin * east[k]))
    }
}

impl Rules {
    pub fn of(text: &str) -> Result<Rules, String> {
        let r: Rules = ron::from_str(text).map_err(|e| e.to_string())?;
        for a in &r.areas {
            if a.outline.len() < 3 {
                return Err(format!("{}: an outline has three corners or more", a.name));
            }
            if a.balconies_facing.is_some_and(|b| !(0.0..=360.0).contains(&b)) {
                return Err(format!("{}: a bearing is 0 to 360 degrees", a.name));
            }
        }
        Ok(r)
    }

    /// Those of the game.
    pub fn game() -> &'static Rules {
        static GAME: LazyLock<Rules> = LazyLock::new(|| Rules::of(FILE).expect("assets/scene-rules.ron"));
        &GAME
    }

    /// The first area that has `on` and holds a place of `frame`; None: no such area reaches into `b`.
    pub(super) fn within<'a>(&'a self, frame: &S2Frame, b: [f64; 4], on: fn(&Area) -> bool) -> Option<impl Fn(P2) -> Option<&'a Area> + use<'a>> {
        let ring = |a: &Area| a.outline.iter().map(|&(lat, lon)| frame.local_of(xyz_of_latlon(lat, lon))).collect::<Vec<P2>>();
        let meets = |r: &(&Area, Vec<P2>)| {
            let o = bounds(&r.1);
            o[0] <= b[1] && o[1] >= b[0] && o[2] <= b[3] && o[3] >= b[2]
        };
        let rings: Vec<(&Area, Vec<P2>)> = self.areas.iter().filter(|a| on(a)).map(|a| (a, ring(a))).filter(meets).collect();
        (!rings.is_empty()).then(|| move |p: P2| rings.iter().find(|(_, r)| inside(r, p)).map(|(a, _)| *a))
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
        assert!(Rules::of("(areas: [(name: \"a\", outline: [(1.0, 2.0), (1.0, 3.0), (2.0, 3.0)], balconies_facing: Some(400.0))])").is_err());
    }
}
