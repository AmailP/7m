//! What the map says of a road, a house or a thing beyond its kind: short lists of a key and a
//! whole number, only what is said ([`Tags`]). What is not said is not there, and what that
//! means is the reader's choice, as is everything a rule can work out (a road's width by its
//! kind, asphalt where no surface is named).

/// What the map says of one object, by key, each once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tags(pub(crate) Vec<(u8, i32)>);

impl Tags {
    pub fn get(&self, key: u8) -> Option<i32> {
        self.0.binary_search_by_key(&key, |t| t.0).ok().map(|n| self.0[n].1)
    }

    pub fn is(&self, key: u8, v: i32) -> bool {
        self.get(key) == Some(v)
    }

    pub fn set(&mut self, key: u8, v: i32) {
        match self.0.binary_search_by_key(&key, |t| t.0) {
            Ok(n) => self.0[n].1 = v,
            Err(n) => self.0.insert(n, (key, v)),
        }
    }

    /// As [`Tags::set`], where something is said.
    pub fn say(&mut self, key: u8, v: Option<i32>) {
        if let Some(v) = v {
            self.set(key, v);
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (u8, i32)> + '_ {
        self.0.iter().copied()
    }

    /// The same of a line walked the other way.
    pub fn turned(&self) -> Tags {
        let mut out = Tags::default();
        for (k, v) in self.iter() {
            match k {
                key::ONEWAY | key::INCLINE => out.set(k, -v),
                key::WALK | key::CYCLE | key::SHOULDER => out.set(k, (v & side::LEFT) << 1 | (v & side::RIGHT) >> 1 | (v & side::APART_LEFT) << 1 | (v & side::APART_RIGHT) >> 1),
                key::NO_OVERTAKING => out.set(k, (v & 1) << 1 | (v & 2) >> 1),
                key::TURNS => out.set(key::TURNS_BACK, v),
                key::TURNS_BACK => out.set(key::TURNS, v),
                _ => out.set(k, v),
            }
        }
        out
    }
}

/// The keys. "Along" is along an object's points.
pub mod key {
    /// A name, a road's number and the lanes' arrows are texts: the value is the text's place in
    /// the brick's own list ([`crate::Brick::texts`]).
    pub const NAME: u8 = 1;
    pub const REF: u8 = 2;
    /// The name of the bridge or tunnel itself.
    pub const OVER_NAME: u8 = 3;
    /// The arrows, lane by lane from the left, as the map writes them ("left|through"): of the
    /// traffic along the points (or of all of a one-way road), and of that against them.
    pub const TURNS: u8 = 4;
    pub const TURNS_BACK: u8 = 5;

    // Of a road or a path.
    pub const LANES: u8 = 10;
    /// [cm]
    pub const WIDTH: u8 = 11;
    /// 1: along, -1: against, 0: both ways.
    pub const ONEWAY: u8 = 12;
    pub const ROUNDABOUT: u8 = 13;
    /// [`super::over`]; of a railway and a stream too.
    pub const OVER: u8 = 14;
    /// Which lies over which where two cross.
    pub const LAYER: u8 = 15;
    /// [`super::surface`]
    pub const SURFACE: u8 = 16;
    /// 1 excellent, 2 good, 3 intermediate, 4 bad, 5 and more: worse.
    pub const SMOOTHNESS: u8 = 17;
    /// [`super::calming`]
    pub const CALMING: u8 = 18;
    /// Whether lane lines are painted; at a crossing, whether it is.
    pub const PAINTED: u8 = 19;
    /// Forbidden to overtake: 1 along, 2 against, 3 both.
    pub const NO_OVERTAKING: u8 = 20;
    /// A pavement, a lane for bicycles, a hard shoulder: [`super::side`]; 0: none.
    pub const WALK: u8 = 21;
    pub const CYCLE: u8 = 22;
    pub const SHOULDER: u8 = 23;
    /// What a slope's sign says, up along the points [per mille]; 10000 and -10000: up and down,
    /// no figure given.
    pub const INCLINE: u8 = 24;
    /// [km/h]; of a speed sign too.
    pub const SPEED: u8 = 25;
    /// The height it is open to [cm].
    pub const CLEARANCE: u8 = 26;
    /// [`super::closed`]; of a car park and a gate too.
    pub const CLOSED: u8 = 27;
    /// A track's grade, 1 (firm) to 5 (soft).
    pub const GRADE: u8 = 28;
    /// Whether it is lit.
    pub const LIT: u8 = 29;

    // Of what stands at a point.
    /// The heading it faces, and the heading of the traffic it is meant for [degrees from north,
    /// clockwise].
    pub const FACES: u8 = 40;
    pub const TRAFFIC: u8 = 41;
    /// A crossing with an island in the middle.
    pub const REFUGE: u8 = 42;
    pub const SHELTER: u8 = 43;
    pub const BENCH: u8 = 44;
    /// A kilometre stone's figure [km].
    pub const KM: u8 = 45;
    /// [`super::mount`], [`super::lamp`]
    pub const MOUNT: u8 = 46;
    pub const LAMP: u8 = 47;

    // Of a building, a wall or a mast.
    /// [cm]
    pub const HEIGHT: u8 = 60;
    pub const STOREYS: u8 = 61;
    pub const ROOF_STOREYS: u8 = 62;
    /// [`super::roof`]
    pub const ROOF: u8 = 63;
    /// Its ridge: 1 along the longer side, 2 across.
    pub const RIDGE: u8 = 64;
    /// Red, green and blue as one number.
    pub const WALL_COLOUR: u8 = 65;
    pub const ROOF_COLOUR: u8 = 66;
    /// [`super::made`]
    pub const MADE: u8 = 67;
    pub const ROOF_MADE: u8 = 68;
    /// [`super::fence`]
    pub const FENCE: u8 = 69;
    /// 1: a historic building (a castle, a tower or a ruin says so by its kind).
    pub const HISTORIC: u8 = 70;
    /// 1: a long wall of the house is a row of houses, each with a front of its own. The map has no
    /// word for it: a rule given to the baker says so.
    pub const IN_ROWS: u8 = 71;

    // Of land, water and rails.
    /// [`super::grows`], [`super::leaf`]
    pub const GROWS: u8 = 80;
    pub const LEAF: u8 = 81;
    /// Whether it runs dry part of the year.
    pub const DRY: u8 = 82;
    /// Whether a wire hangs over a railway.
    pub const WIRED: u8 = 83;
}

/// The keys whose value is a text.
pub(crate) const TEXTS: [u8; 5] = [key::NAME, key::REF, key::OVER_NAME, key::TURNS, key::TURNS_BACK];

/// How a stretch of a road, a railway or a stream lies; on the ground where nothing is said.
pub mod over {
    pub const BRIDGE: i32 = 1;
    pub const TUNNEL: i32 = 2;
    /// Through a house.
    pub const PASSAGE: i32 = 3;
}

/// What it is paved with, as the map says it. Folded together: cobblestone with
/// unhewn_cobblestone, gravel with fine_gravel, dirt with ground, earth and mud, grass with
/// grass_paver, asphalt with chipseal, concrete with its plates and lanes.
pub mod surface {
    pub const ASPHALT: i32 = 1;
    pub const CONCRETE: i32 = 2;
    /// Paved, no more said.
    pub const PAVED: i32 = 3;
    pub const SETT: i32 = 4;
    pub const COBBLES: i32 = 5;
    pub const SLABS: i32 = 6;
    pub const PEBBLES: i32 = 7;
    pub const GRAVEL: i32 = 8;
    pub const COMPACTED: i32 = 9;
    pub const UNPAVED: i32 = 10;
    pub const DIRT: i32 = 11;
    pub const GRASS: i32 = 12;
    pub const SAND: i32 = 13;
    pub const ROCK: i32 = 14;
    pub const WOOD: i32 = 15;
    pub const METAL: i32 = 16;
}

/// What slows the traffic. Folded together: every kind of narrowing and chicane.
pub mod calming {
    pub const TABLE: i32 = 1;
    pub const HUMP: i32 = 2;
    pub const NARROW: i32 = 3;
}

/// The sides something runs on, added up; the last two: there, and mapped as a way of its own.
pub mod side {
    pub const LEFT: i32 = 1;
    pub const RIGHT: i32 = 2;
    pub const APART_LEFT: i32 = 4;
    pub const APART_RIGHT: i32 = 8;
}

/// Who is kept out.
pub mod closed {
    pub const PRIVATE: i32 = 1;
    /// Open on foot, closed to cars.
    pub const TO_CARS: i32 = 2;
}

/// What a lamp hangs on.
pub mod mount {
    pub const MAST: i32 = 1;
    pub const BENT_MAST: i32 = 2;
    pub const WALL: i32 = 3;
    pub const WIRE: i32 = 4;
}

/// A lamp's light. Folded together: all the older kinds of white light.
pub mod lamp {
    pub const LED: i32 = 1;
    pub const SODIUM: i32 = 2;
    pub const WHITE: i32 = 3;
}

/// A roof's shape. Folded together: the rarer shapes with the one they look like from the
/// road (skillion, gambrel, round: gabled; pyramidal, mansard, dome: hipped).
pub mod roof {
    pub const FLAT: i32 = 1;
    pub const GABLE: i32 = 2;
    pub const HIP: i32 = 3;
}

/// What a house, a wall or a fence is made of. Folded together: every kind of stone, of
/// brick, and tiles with slate.
pub mod made {
    pub const STONE: i32 = 1;
    /// Stones laid without mortar.
    pub const DRY_STONE: i32 = 2;
    pub const BRICK: i32 = 3;
    pub const CONCRETE: i32 = 4;
    pub const PLASTER: i32 = 5;
    pub const WOOD: i32 = 6;
    pub const METAL: i32 = 7;
    pub const GLASS: i32 = 8;
    pub const TILES: i32 = 9;
}

/// A fence's kind. Folded together: wires with netting, poles with rails and wood.
pub mod fence {
    pub const RAILING: i32 = 1;
    pub const NETTING: i32 = 2;
    pub const POLES: i32 = 3;
}

/// What is grown. Folded together: apples, pears and every other fruit; oranges and
/// mandarins with lemons.
pub mod grows {
    pub const VINES: i32 = 1;
    pub const OLIVES: i32 = 2;
    pub const CHESTNUTS: i32 = 3;
    pub const LEMONS: i32 = 4;
    pub const FRUIT: i32 = 5;
}

pub mod leaf {
    pub const BROAD: i32 = 1;
    pub const NEEDLE: i32 = 2;
    pub const MIXED: i32 = 3;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_walked_the_other_way_says_the_same_of_the_world() {
        let mut t = Tags::default();
        for (k, v) in [(key::INCLINE, 80), (key::WALK, side::LEFT | side::APART_RIGHT), (key::ONEWAY, 1), (key::TURNS, 4), (key::NO_OVERTAKING, 1), (key::WIDTH, 420)] {
            t.set(k, v);
        }
        let b = t.turned();
        assert_eq!([key::INCLINE, key::WALK, key::ONEWAY, key::TURNS_BACK, key::NO_OVERTAKING, key::WIDTH].map(|k| b.get(k)), [Some(-80), Some(side::RIGHT | side::APART_LEFT), Some(-1), Some(4), Some(2), Some(420)]);
        assert!(b.get(key::TURNS).is_none() && b.turned() == t);
    }
}
