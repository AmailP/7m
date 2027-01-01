//! The figure contract: the pieces a figure in a car has, the least and most of each measure,
//! and the names by which a figure's file and a car's markers meet. One table, `CONTRACT`, for
//! the reader of a figure's file (`figure`), the readers of a car's (`model_contract`,
//! `model_car`), the tests and the docs ("Figures" in `docs/developing.md`).
//!
//! Which figures there are, their sizes and outfits come from the figures' files; who sits
//! where, and where feet, hands and the wheel are, from the cars'. Nothing of either is here:
//! a test reads this file for their names (`figure::tests`). The rule that seats a figure on a
//! car's markers is `figure::Figure::posed`.

use crate::model_contract::{self, word, MaterialIs};
use std::fmt;

/// The folder of the figures' files in a folder of models.
pub const FOLDER: &str = "people";

// ---- Ranges ----------------------------------------------------------------------------------

/// The least and most of a measure: metres or degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub least: f32,
    pub most: f32,
}

/// How far past a limit still counts as on it [m, or degrees]. An assumption: ten times what a
/// file's way through Blender loses (1e-5), so a figure made to a limit is not refused for a
/// rounding, and nothing an eye can see.
pub const SLACK: f32 = 1e-4;

impl Range {
    /// Whether `x` is within the range (a figure that is no number is not).
    pub fn holds(&self, x: f32) -> bool {
        x >= self.least - SLACK && x <= self.most + SLACK
    }
}

impl fmt::Display for Range {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let places = f.precision().unwrap_or(3);
        write!(f, "{:.places$} to {:.places$}", self.least, self.most)
    }
}

/// The margin of the first ranges, either way: an assumption, from no measurement.
const MARGIN: f32 = 0.15;

/// A first range, an assumption: today's figure with 15 % either way (`MARGIN`), to be replaced
/// by the cars' measured limits (step 6 of `docs/superpowers/specs/2026-12-23-car-figures-
/// design.md`). `today` is measured in that figure's file as `figure` measures it. The file is kept
/// as it was built on 23 December 2026, with the limbs of an adult of middle size from published
/// body-size tables; its script comes into the repository with stage 4 of
/// `docs/superpowers/specs/2026-12-24-models-in-the-repository-design.md`.
const fn first(today: f32) -> Range {
    first_of(today, today)
}

/// `first`, for a range that holds two of today's figures, the smaller one given first.
const fn first_of(low: f32, high: f32) -> Range {
    Range {
        least: low * (1.0 - MARGIN),
        most: high * (1.0 + MARGIN),
    }
}

/// How far a piece's mesh may start or stop from its pivot and its end, along the line between
/// them, and how far its middle may be from that line [m]: a mesh drawn about another place than
/// its joint. Assumptions: today's figure, as `first`: its trunk starts 9.5 cm under the hip
/// point, and the middle of its shin, shoe and all, is 6 cm ahead of the line.
pub const OVER: f32 = 0.095 * (1.0 + MARGIN);
pub const ASIDE: f32 = 0.06 * (1.0 + MARGIN);

/// How far a pair of root joints may be ahead of the hip point or behind it, and their middle to
/// a side [m]. An assumption: 15 % (`MARGIN`) of today's shoulder width, 0.33 m; its own are at
/// nought.
pub const JOINT_OFF: f32 = 0.33 * MARGIN;

/// An opacity from here up is solid (as `model_car::faces_off` has it): the rest is a rounding.
pub const SOLID: f32 = 0.999;

/// More triangles in one outfit than this are said with a warning: a figure is drawn in every
/// driven car. An assumption: twice today's 256, as a car's file is held to twice its model in
/// code (`model_car`).
pub const MANY_TRIANGLES: usize = 512;

// ---- What the table is made of ---------------------------------------------------------------

/// The figure's own left and right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub const BOTH: [Side; 2] = [Side::Left, Side::Right];

    /// What ends a node's name on this side, after a `_`.
    pub fn letter(self) -> &'static str {
        match self {
            Side::Left => "l",
            Side::Right => "r",
        }
    }
}

/// A node's name: `name`, or on a side `name_l`, `name_r`.
pub fn sided(name: &str, side: Option<Side>) -> String {
    match side {
        Some(side) => format!("{name}_{}", side.letter()),
        None => name.into(),
    }
}

/// Where a piece ends: its length is from its own pivot to there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    /// At the pivot of the piece that goes on from it.
    Joint(&'static str),
    /// At a reference: a node without faces, under the piece.
    Reference(&'static str),
    /// Nowhere: its length is the height of its own mesh.
    Mesh,
}

/// A piece of a figure: a node with faces, its pivot at its joint.
pub struct Piece {
    pub name: &'static str,
    /// Comes twice, `NAME_l` and `NAME_r`.
    pub sides: bool,
    /// The piece it hangs on (the figure's root for the trunk). In the file it is a child of
    /// that piece or of the root.
    pub on: &'static str,
    pub end: End,
    /// Pivot to end [m].
    pub length: Range,
    /// Its whole extent across that line, left to right as the figure stands [m]: gloves and
    /// shoes included, and what an outfit puts on it, since that is what can touch a car.
    pub width: Range,
    /// The same, front to back [m].
    pub depth: Range,
}

impl Piece {
    /// The sides its nodes are on.
    pub fn copies(&self) -> &'static [Option<Side>] {
        const TWO: [Option<Side>; 2] = [Some(Side::Left), Some(Side::Right)];
        match self.sides {
            true => &TWO,
            false => &[None],
        }
    }
}

/// Which way a limb's middle joint goes, the car's up or down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bend {
    Up,
    Down,
}

/// A place in a figure's file: a node without faces under a piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reference {
    pub name: &'static str,
    pub on: &'static str,
}

/// A limb: two pieces that the rule brings to a car's marker.
pub struct Limb {
    /// From the trunk outwards.
    pub parts: [&'static str; 2],
    /// What its root joint is called in messages.
    pub joint: &'static str,
    /// Between its left and right root joints [m].
    pub apart: Range,
    /// Their height over the hip point [m].
    pub high: Range,
    /// The marker it goes to in a car's file (`target`).
    pub to: &'static str,
    /// The car's node that the driver's holds and goes round with: the marker hangs on it.
    pub holds: Option<&'static str>,
    /// Where its end lies in a car without the marker, one on each side. None: every seat
    /// needs the marker.
    pub idle: Option<Reference>,
    pub bend: Bend,
    /// The property of a figure's root that says how far the middle joint is turned outwards
    /// [degrees] (`FigureContract::out_deg`).
    pub out_deg: &'static str,
}

pub struct FigureContract {
    /// The one root's name in every figure's file.
    pub root: &'static str,
    /// The piece on the seat's marker, its pivot the hip point; and the one at its top.
    pub trunk: &'static str,
    pub head: &'static str,
    pub pieces: &'static [Piece],
    /// In the order they are posed: one that lies idle on another limb comes after it.
    pub limbs: &'static [Limb],
    /// References a file may have beside those of its pieces and limbs.
    pub may: &'static [Reference],
    /// What an outfit's part may move with (`FOLLOWS`).
    pub follows: &'static [&'static str],
    /// Hip point to the top of whatever is on the head in any outfit, the trunk upright [m].
    pub seated_height: Range,
    /// How far elbows and knees are turned outwards [degrees].
    pub out_deg: Range,
    /// The property of a figure's root that says how far its hands go round with what they hold,
    /// each way [degrees], and its range. Beyond that they stay, and it slides through them.
    pub hands_fixed: &'static str,
    pub hands_fixed_deg: Range,
}

/// The figure that sits where a car's marker names none, by its file's name: the one called as
/// every figure's root is. (By this rule and not by the order of the files: one more figure
/// changes no car.)
pub const SHARED: &str = CONTRACT.root;

// ---- The table -------------------------------------------------------------------------------

/// Every range here is an assumption, nearly all of them a first range: today's figure with 15 %
/// either way, to be replaced by the cars' measured limits (step 6). See `first`.
pub const CONTRACT: FigureContract = FigureContract {
    root: "figure",
    trunk: "torso",
    head: "head",
    pieces: PIECES,
    limbs: LIMBS,
    may: &[Reference {
        name: "eye",
        on: "head",
    }],
    follows: &["torso", "head"],
    // First range, an assumption: 0.44 to the neck and 0.29 above it to the highest headwear.
    seated_height: first(0.73),
    // First range, an assumption: today's knees are turned 8 degrees and its elbows 20, and the
    // one range holds both.
    out_deg: first_of(8.0, 20.0),
    hands_fixed: "m7_hands_fixed_deg",
    // An assumption, from no measurement: less is a hand that hardly follows, and at a quarter of
    // a turn each hand is where the wheel's middle was.
    hands_fixed_deg: Range {
        least: 10.0,
        most: 90.0,
    },
};

const PIECES: &[Piece] = &[
    Piece {
        name: "torso",
        sides: false,
        on: "figure",
        end: End::Joint("head"),
        // First ranges, assumptions: today's trunk, in the wider of its outfits.
        length: first(0.44),
        width: first(0.36),
        depth: first(0.239),
    },
    Piece {
        name: "head",
        sides: false,
        on: "torso",
        end: End::Mesh,
        // First ranges, assumptions: today's bare head is 0.20 high; its widest and deepest
        // headwear.
        length: first(0.20),
        width: first(0.26),
        depth: first(0.28),
    },
    Piece {
        name: "upper_arm",
        sides: true,
        on: "torso",
        end: End::Joint("forearm"),
        // First ranges, assumptions: today's shoulder to elbow, and its sleeve.
        length: first(0.33),
        width: first(0.07),
        depth: first(0.07),
    },
    Piece {
        name: "forearm",
        sides: true,
        on: "upper_arm",
        end: End::Reference("grip"),
        // First ranges, assumptions: today's elbow to the palm, and its glove.
        length: first(0.37),
        width: first(0.07),
        depth: first(0.08),
    },
    Piece {
        name: "thigh",
        sides: true,
        on: "torso",
        end: End::Joint("shin"),
        // First ranges, assumptions: today's hip joint to knee, and its trouser leg.
        length: first(0.43),
        width: first(0.10),
        depth: first(0.10),
    },
    Piece {
        name: "shin",
        sides: true,
        on: "thigh",
        end: End::Reference("sole"),
        // First ranges, assumptions: today's knee to the ball of the foot; the depth is its
        // shoe's, heel to toe.
        length: first(0.47),
        width: first(0.09),
        depth: first(0.22),
    },
];

const LIMBS: &[Limb] = &[
    Limb {
        parts: ["thigh", "shin"],
        joint: "hip joints",
        // First range, an assumption: today's hip joints.
        apart: first(0.17),
        // First range, an assumption: today's are at the hip point's height.
        high: Range {
            least: -JOINT_OFF,
            most: JOINT_OFF,
        },
        to: "foot",
        holds: None,
        idle: None,
        bend: Bend::Up,
        out_deg: "m7_knee_out_deg",
    },
    Limb {
        parts: ["upper_arm", "forearm"],
        joint: "shoulders",
        // First range, an assumption: today's shoulder joints.
        apart: first(0.33),
        // First range, an assumption: today's are 8 cm under the neck.
        high: first(0.36),
        to: "hand",
        holds: Some("steering_wheel"),
        idle: Some(Reference {
            name: "rest",
            on: "thigh",
        }),
        bend: Bend::Down,
        out_deg: "m7_elbow_out_deg",
    },
];

/// The piece of this name (without its side).
pub fn piece(name: &str) -> Option<&'static Piece> {
    PIECES.iter().find(|p| p.name == name)
}

// ---- Properties ------------------------------------------------------------------------------

/// On a figure's root: its outfits (`figure::Outfit`).
pub const OUTFITS: &str = "m7_outfits";
/// On an outfit's part: the piece it moves with.
pub const FOLLOWS: &str = "m7_follows";
/// On a seat's marker: the file of the figure that sits there, without `.glb`, and its outfit.
/// Without them the first of each, in name order.
pub const SEAT_FIGURE: &str = "m7_figure";
pub const SEAT_OUTFIT: &str = "m7_outfit";
/// On a marker that stands on the root: the node it belongs to, whose turning it follows from
/// its place as the file has it.
pub const PARENT: &str = "m7_parent";

// ---- Names in the files ----------------------------------------------------------------------

/// What a figure's file is read with (`model_read::read`): any node and material, for its outfits
/// name their own. `figure::Figure::new` holds the nodes to `CONTRACT`.
pub fn file() -> model_contract::Contract {
    model_contract::Contract {
        any_root: false,
        root: CONTRACT.root,
        parts: Vec::new(),
        may: Vec::new(),
        repeats: Vec::new(),
        also: |_| true,
        materials: |_| Ok(MaterialIs::Fixed),
    }
}

/// The one in the driver's seat: the markers of its limbs have no name after the side.
pub const DRIVER: &str = "driver";

/// What a seat's marker begins with.
const SEAT: &str = "seat_";

/// A marker in a car's file: a node without faces that says where a figure goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark<'a> {
    /// `seat_<who>`: the hip point, turned as the trunk leans.
    Seat(&'a str),
    /// Where a limb (its place in `CONTRACT.limbs`) goes: `<to>_<side>` for the driver,
    /// `<to>_<side>_<who>` for another seat.
    Target {
        limb: usize,
        side: Side,
        who: &'a str,
    },
}

/// The marker a node of a car's file is, by its name.
pub fn mark(name: &str) -> Option<Mark<'_>> {
    if let Some(who) = name.strip_prefix(SEAT) {
        return word(who).then_some(Mark::Seat(who));
    }
    for (limb, l) in LIMBS.iter().enumerate() {
        for side in Side::BOTH {
            let Some(rest) = name.strip_prefix(sided(l.to, Some(side)).as_str()) else {
                continue;
            };
            let who = match rest.strip_prefix('_') {
                None if rest.is_empty() => DRIVER,
                // (The driver's have one name.)
                Some(who) if word(who) && who != DRIVER => who,
                _ => continue,
            };
            return Some(Mark::Target { limb, side, who });
        }
    }
    None
}

/// Whether a node of a car's file is a marker, by its name.
pub fn is_mark(name: &str) -> bool {
    mark(name).is_some()
}

/// The name of a seat's marker.
pub fn seat(who: &str) -> String {
    format!("{SEAT}{who}")
}

/// The name of the marker that a limb goes to.
pub fn target(limb: &Limb, side: Side, who: &str) -> String {
    let name = sided(limb.to, Some(side));
    match who {
        DRIVER => name,
        _ => format!("{name}_{who}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table names only what it has, its ranges are ranges, and a limb that lies idle on
    /// another is posed after it.
    #[test]
    fn the_table_holds_together() {
        let c = &CONTRACT;
        assert!(piece(c.trunk).is_some_and(|p| p.on == c.root));
        assert!(piece(c.head).is_some_and(|p| p.on == c.trunk));
        let range = |r: Range, what: &str| {
            assert!(0.0 < r.least && r.least <= r.most, "{what}: {r}");
        };
        for p in c.pieces {
            assert!(p.on == c.root || piece(p.on).is_some(), "{}", p.name);
            if let End::Joint(next) = p.end {
                assert!(piece(next).is_some_and(|n| n.on == p.name), "{}", p.name);
            }
            for r in [p.length, p.width, p.depth] {
                range(r, p.name);
            }
        }
        for name in c.follows.iter().chain(c.may.iter().map(|r| &r.on)) {
            assert!(piece(name).is_some(), "{name}");
        }
        for (i, l) in c.limbs.iter().enumerate() {
            range(l.apart, l.joint);
            let [a, b] = l.parts.map(|n| piece(n).unwrap());
            assert!(a.sides && b.sides && a.on == c.trunk, "{}", l.joint);
            assert_eq!(a.end, End::Joint(b.name));
            assert!(matches!(b.end, End::Reference(_)), "{}", b.name);
            if let Some(idle) = l.idle {
                let lies_on = |l: &Limb| l.parts.contains(&idle.on);
                assert!(c.limbs[..i].iter().any(lies_on), "{}", idle.name);
            }
        }
        for r in [c.seated_height, c.out_deg, c.hands_fixed_deg] {
            range(r, "the whole figure");
        }
        // The head stands on the trunk: with every measure at its least, and at its most, there
        // is room for one.
        let (tall, trunk) = (c.seated_height, piece(c.trunk).unwrap().length);
        assert!(tall.least > trunk.least && tall.most > trunk.most);
    }

    #[test]
    fn a_range_takes_its_limits_and_no_more() {
        let r = Range {
            least: 0.38,
            most: 0.47,
        };
        for x in [0.38, 0.47, 0.42, 0.38 - 0.5 * SLACK] {
            assert!(r.holds(x), "{x}");
        }
        for x in [0.379, 0.471, f32::NAN, f32::INFINITY, -0.42] {
            assert!(!r.holds(x), "{x}");
        }
        assert_eq!(format!("{r} {r:.1}"), "0.380 to 0.470 0.4 to 0.5");
    }

    #[test]
    fn marker_names() {
        assert_eq!(mark("seat_driver"), Some(Mark::Seat(DRIVER)));
        assert_eq!(mark("seat_rear_2"), Some(Mark::Seat("rear_2")));
        for (limb, l) in CONTRACT.limbs.iter().enumerate() {
            for side in Side::BOTH {
                for who in [DRIVER, "passenger", "rear_l"] {
                    let name = target(l, side, who);
                    assert_eq!(
                        mark(&name),
                        Some(Mark::Target { limb, side, who }),
                        "{name}"
                    );
                }
            }
        }
        for name in [
            "seat",
            "seat_",
            "seat_Driver",
            "seat_2",
            "seats_driver",
            "foot",
            "foot_",
            "foot_x",
            "foot_left",
            "foot_l_",
            "foot_l_driver",
            "foot_l_2",
            "hand_l.001",
            "hands_l",
            "rest_l",
            "grip_l",
            "elbow_l",
            "head",
            "",
        ] {
            assert_eq!(mark(name), None, "{name}");
        }
    }
}
