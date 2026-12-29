//! Who sits in the front seats, and what they weigh. Each car's module says who sits in it
//! by default (`DEFAULT_OCCUPANTS`, today's car to the bit) and which front seats it has,
//! and builds its parameters for any occupants (its `*_for` functions).
//!
//! An occupant is not a point at the hips: each car shares its driver over the frame nodes
//! round the seat. The other front seat's nodes are the driver's mirrored (`_l` to `_r` and
//! back; a node on the centreline stays), which the frames allow because they are exact
//! mirrors. The mass centre of an occupant follows from the shares.
//!
//! A driver on the other seat replaces the default one at the same place in the frame's
//! mass list. A passenger is kept apart in [`FrameDef::aboard`]: the springs are set for
//! the car with its driver alone, and the passenger then loads them.
//!
//! Simplification: the passenger sits where the driver's shares put the driver, mirrored, and
//! the shares put an occupant's mass centre further outboard than a seat's middle: 0.439 m
//! from the centreline in the city car (0.27 m intended by its comment), 0.491 m in the
//! hatchback 4x4 (0.35 m intended), 0.533 m in the saloon, 0.519 m in the cup hatchback,
//! 0.40 m in the minibus, 0.356 m in the roadster. The lean with a passenger goes with this distance:
//! by the two stated intents it is overstated about 1.6 times in the city car and 1.4 times
//! in the hatchback 4x4; likely overstated in the saloon and the cup hatchback; the minibus's
//! and the roadster's distances are those of a seat (no intended figure stated for these
//! four). The passenger's shares
//! are to be set from the seat's own point when the seats get one: the next stage, before a
//! player can choose a passenger.

use serde::{Deserialize, Serialize};
use crate::frame::FrameDef;

/// Rated mass of an occupant [kg]. Basis: type-approval regulation: the driver and each
/// passenger of a car are rated at 75 kg at the seat's reference point (EU masses and
/// dimensions regulation of 2012, consolidated text of July 2017, read 23 December 2026);
/// today's figure in every car. (Where the mass sits in a car's frame is the car's own
/// table of nodes, not the regulation's point. The cup hatchback's race driver, with suit
/// and helmet, has a figure of its own.)
pub const OCCUPANT_KG: f64 = 75.0;

/// A front seat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Seat {
    Left,
    Right,
}

impl Seat {
    /// The other front seat.
    pub const fn other(self) -> Seat {
        match self {
            Seat::Left => Seat::Right,
            Seat::Right => Seat::Left,
        }
    }
}

/// Who sits in front: the driver on one seat and, if there is one, the passenger on the
/// other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Occupants {
    pub driver: Seat,
    pub passenger: bool,
}

impl Occupants {
    /// The driver alone.
    pub const fn driver_only(driver: Seat) -> Occupants {
        Occupants { driver, passenger: false }
    }

    /// The same driver with a passenger beside.
    pub const fn with_passenger(self) -> Occupants {
        Occupants { driver: self.driver, passenger: true }
    }

    /// The passenger's seat, if there is a passenger.
    pub fn passenger_seat(self) -> Option<Seat> {
        self.passenger.then_some(self.driver.other())
    }
}

/// A passenger was asked for in a car, or a trim of it, that has no seat for one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoPassengerSeat;

impl std::fmt::Display for NoPassengerSeat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the car has no passenger seat")
    }
}

impl std::error::Error for NoPassengerSeat {}

/// The frame node `node`, or its mirror image: `_l` and `_r` change places, a node without
/// a side stays.
pub(crate) fn node_on(node: &str, mirrored: bool) -> String {
    if mirrored {
        if let Some(base) = node.strip_suffix("_l") {
            return format!("{base}_r");
        }
        if let Some(base) = node.strip_suffix("_r") {
            return format!("{base}_l");
        }
    }
    node.to_string()
}

/// Put the passenger aboard `f`, if there is one. `at`: the nodes and masses [kg] of an
/// occupant on the seat `table_seat` (the car's driver table); mirrored when the passenger
/// sits on the other one.
pub(crate) fn seat_passenger<'a>(f: &mut FrameDef, occupants: Occupants, table_seat: Seat, at: impl Iterator<Item = (&'a str, f64)>) {
    let Some(seat) = occupants.passenger_seat() else {
        return;
    };
    for (node, kg) in at {
        f.put_aboard(&node_on(node, seat != table_seat), kg, "passenger");
    }
}
