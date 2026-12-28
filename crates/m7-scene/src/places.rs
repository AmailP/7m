//! The places of the world scene: where G and `--at NAME` put the car. The bricks' headers name
//! them, from the map; where the car starts there is chosen in `metadata/` ([`crate::metadata`]).

use crate::s2cell::{xyz_of_latlon, Cell, MAX_LEVEL};

/// The level of the bricks' cells (`world_bricks::BRICK_LEVEL` of the game; a test there
/// holds the two together).
pub const BRICK_LEVEL: u8 = 11;
/// How far from a place of the map its start may lie on a road [m]: as far as a jump from
/// the globe looks for one (`globe_jump::ROAD_REACH`) and as the baker takes a village to
/// be on its route.
pub const REACH: f64 = 1500.0;

/// A place a car can be put at.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    /// The map's word (town, village, hamlet, suburb, city_limit, ...), or `challenge`.
    pub kind: String,
    /// Where the map has it: latitude and longitude [deg]. The brick this lies in is the
    /// one it belongs to ([`Place::home`]), wherever on the roads beside it the car starts.
    pub point: [f64; 2],
    /// Where the car starts: latitude and longitude [deg].
    pub at: [f64; 2],
    /// The compass bearing it faces there [deg]; none: on the road nearest `at`.
    pub heading_deg: Option<f64>,
    /// The brick `at` lies in: with it absent, the place is not offered.
    pub brick: Cell,
    /// Whether G stops there.
    pub stop: bool,
}

/// Whether G stops at places of this kind (`lot`: the
/// place a brick's own starts are about, such as the platform's lot, whose named starts,
/// `lot-start`, G passes by).
pub fn stops(kind: &str) -> bool {
    matches!(kind, "town" | "village" | "challenge" | "lot")
}

impl Place {
    pub fn new(name: &str, kind: &str, at: [f64; 2], heading_deg: Option<f64>) -> Place {
        Place { name: name.into(), kind: kind.into(), point: at, at, heading_deg, brick: Cell::of_latlon(at[0], at[1], BRICK_LEVEL), stop: stops(kind) }
    }

    /// This place with the start chosen for it.
    pub fn starting(&self, s: &crate::metadata::Start) -> Place {
        Place { stop: self.stop, point: self.point, ..Place::new(&self.name, &self.kind, s.at, Some(s.heading_deg)) }
    }

    /// The brick it lies in on the map.
    pub fn home(&self) -> Cell {
        Cell::of_latlon(self.point[0], self.point[1], BRICK_LEVEL)
    }

    /// Its place in the order G goes through: along S2's curve, which goes from a cell to
    /// one beside it, then by name; the same whatever else is in the list.
    pub fn order(&self) -> (u64, &str) {
        (Cell::of_latlon(self.at[0], self.at[1], MAX_LEVEL).id(), &self.name)
    }
}

/// Metres between two points of the earth, near enough for ones a few km apart.
pub fn metres(a: [f64; 2], b: [f64; 2]) -> f64 {
    let (p, q) = (xyz_of_latlon(a[0], a[1]), xyz_of_latlon(b[0], b[1]));
    6_371_000.0 * (0..3).map(|k| (p[k] - q[k]).powi(2)).sum::<f64>().sqrt()
}
