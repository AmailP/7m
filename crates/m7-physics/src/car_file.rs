//! A car from its file, `car.ron`: what it is and how it drives, in RON. The figures in it are
//! those the physics uses, so [`CarFile::params`] gives a [`CarParams`] with every figure of
//! the file to the bit. A comment beside a figure says what it is based on.
//!
//! The chassis is written for the right-hand side and mirrored, as [`crate::frame`] says: a
//! node off the centreline stands for a pair, `NAME_r` and `NAME_l`. The order of the nodes,
//! members and masses is the order they are added up in, so it is part of the car's last
//! digits.
//!
//! What a fitted part's figures follow when a player changes them is a law named in the file
//! (`tyre::Inflation`, `params::CoilOver::lever`, `axle::InnerBar`).

use crate::driveline::{BrakeParams, DiffMount, DriveLayout, DrivelineParams};
use crate::engine::EngineParams;
use crate::frame::{FrameDef, FrameParams, TubeKind};
use crate::occupants::{node_on, seat_passenger, NoPassengerSeat, Occupants, Seat};
use crate::params::{Aero, Axle, Body, BodyContact, CarParams, CoilOver, Rim, Steering, Suspension};
use crate::turbo::P0;
use crate::tyre::TyreParams;
use nalgebra::Vector3;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The form of the files this build reads.
pub const FORMAT: u32 = 1;

/// The name of a car's file in its folder.
pub const NAME: &str = "car.ron";

/// Pairs of contact points the physics takes (`BodyContact`).
const MAX_CONTACT_PAIRS: usize = 24;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CarFile {
    pub format: u32,
    pub physics: Physics,
    /// What the game is told of the car beside its physics. The game reads it (`m7-app`,
    /// `cars::game`); here it is passed over.
    #[serde(default, skip_serializing)]
    #[allow(dead_code)]
    game: Unread,
}

/// A part of a file that is there and not read.
#[derive(Clone, Copy, Debug, Default)]
struct Unread;

impl<'de> Deserialize<'de> for Unread {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Unread, D::Error> {
        serde::de::IgnoredAny::deserialize(d).map(|_| Unread)
    }
}

/// Everything the physics is told of a car, with the engines and tyres it can have: the
/// first of each is what it comes with.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Physics {
    pub wheelbase: f64,
    pub track_front: f64,
    pub track_rear: f64,
    pub chassis: Chassis,
    pub front: AxleEnd,
    pub rear: AxleEnd,
    pub tyres: Vec<TyreSet>,
    pub engines: Vec<EngineParams>,
    pub gearbox: DrivelineParams,
    pub drive: DriveLayout,
    pub brakes: BrakeParams,
    pub aero: Aero,
    pub steering: Steering,
    #[serde(default = "half", skip_serializing_if = "is_half")]
    pub cross_weight: f64,
    #[serde(default, skip_serializing_if = "Numerics::is_usual")]
    pub numerics: Numerics,
}

/// An axle with its springs, dampers and bar.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AxleEnd {
    pub suspension: Suspension,
    pub static_camber_deg: f64,
    pub static_toe_in_deg: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub caster_adjust_deg: f64,
    pub springs: CoilOver,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub anti_roll_bar: f64,
}

/// A set of tyres on their rims: front, rear.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TyreSet {
    /// Its key in saved setups and on the command line.
    pub key: String,
    pub name: String,
    /// The tyres' section width [m], front and rear alike: the car's wheels are drawn at it and at
    /// the front tyre's radius (none: as its model has them).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<f64>,
    /// Fitted at the pressures the car has at the time; if not, at its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keeps_pressures: bool,
    pub front: TyreParams,
    pub rear: TyreParams,
    pub rim: Rim,
}

/// The body structure, what it is made of and what it carries.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chassis {
    /// Name and place [m]; off the centreline (z above 0) it stands for the pair.
    pub nodes: Vec<(String, (f64, f64, f64))>,
    pub members: Vec<Member>,
    pub panels: Vec<[String; 4]>,
    pub sections: FrameParams,
    pub masses: Vec<Mass>,
    pub driver: Driver,
    /// The front seats there are, the driver's among them.
    pub seats: Vec<Seat>,
    /// `FrameDef::torsion_nodes`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub torsion_nodes: Option<(String, [String; 2])>,
    pub twist_nodes: [String; 2],
    pub contact: BodyContact,
}

/// A tube of the frame, between nodes named without their side.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Member {
    /// One on each side.
    Pair(String, String, TubeKind),
    /// One, from the first's right-hand node to the second's left-hand one.
    Cross(String, String, TubeKind),
}

/// A mass on the frame [kg].
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Mass {
    /// Halved over a node's two sides, the node named without its side.
    Both(String, f64, String),
    /// On one node, by its full name.
    At(String, f64, String),
    /// On one node, by its full name, on the driver's side: it changes sides with the driver.
    WithDriver(String, f64, String),
    /// The driver, here in the order of the masses.
    Driver,
}

/// The driver, shared over the nodes round the seat.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Driver {
    pub seat: Seat,
    pub label: String,
    pub on: Vec<Load>,
}

/// A share of an occupant [kg], as [`Mass`].
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Load {
    Both(String, f64),
    At(String, f64),
}

/// How finely the car is worked out: usually left to the defaults.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Numerics {
    pub max_step: f64,
    pub n_flex: usize,
    pub flex_cap_hz: f64,
    pub modal_damping: f64,
    pub gravity: f64,
    pub start_gear: i32,
    pub settle_time: f64,
}

impl Default for Numerics {
    fn default() -> Numerics {
        Numerics { max_step: 0.001, n_flex: 6, flex_cap_hz: 150.0, modal_damping: 0.03, gravity: 9.81, start_gear: 1, settle_time: 3.0 }
    }
}

impl Numerics {
    fn is_usual(&self) -> bool {
        *self == Numerics::default()
    }
}

fn half() -> f64 {
    0.5
}

fn is_half(v: &f64) -> bool {
    *v == 0.5
}

/// (Minus zero is written out: it is another number to the bit.)
pub(crate) fn is_zero(v: &f64) -> bool {
    v.to_bits() == 0
}

/// RON as the files have it: a kind's fields in its own brackets, an optional field without
/// `Some`.
pub fn notation() -> ron::Options {
    use ron::extensions::Extensions;
    ron::Options::default().with_default_extension(Extensions::UNWRAP_VARIANT_NEWTYPES | Extensions::IMPLICIT_SOME)
}

/// Everything wrong with a file, one fault a line, each with the file and, where it is
/// known, the line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarFileError(pub String);

impl std::fmt::Display for CarFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for CarFileError {}

impl CarFile {
    /// The car of a file's text; `file` is its name in what is said of it.
    pub fn read(file: &str, text: &str) -> Result<CarFile, CarFileError> {
        // (The format before the rest: a file of another one has other fields.)
        if let Ok(Head { format }) = notation().from_str(text) {
            if format != FORMAT {
                return Err(CarFileError(format!("{file}: format {format}, and this build reads format {FORMAT}")));
            }
        }
        if let Some(n) = text.lines().position(|l| has_non_finite(without_comment(l))) {
            return Err(CarFileError(format!("{file}, line {}: a figure is a finite number", n + 1)));
        }
        let car: CarFile = notation()
            .from_str(text)
            .map_err(|e| CarFileError(format!("{file}, line {}: {}", e.span.start.line, e.code)))?;
        let faults = car.faults();
        if faults.is_empty() {
            return Ok(car);
        }
        let lines: Vec<String> = faults
            .into_iter()
            .map(|f| {
                match f.line(text) {
                    Some(n) => format!("{file}, line {}: {}", n + 1, f.what),
                    None => format!("{file}: {}", f.what),
                }
            })
            .collect();
        Err(CarFileError(lines.join("\n")))
    }

    /// The car of the folder `folder`.
    pub fn load(folder: &Path) -> Result<CarFile, CarFileError> {
        let path = folder.join(NAME);
        let file = path.display().to_string();
        let text = std::fs::read_to_string(&path).map_err(|e| CarFileError(format!("{file}: {e}")))?;
        CarFile::read(&file, &text)
    }

    /// Whether the car can be built and stands still on its wheels, on each of its tyre sets: what
    /// is wrong with a file and only the building tells. About a tenth of a second a set.
    pub fn try_building(&self, file: &str) -> Result<(), CarFileError> {
        for t in &self.physics.tyres {
            self.stands_on(t).map_err(|why| CarFileError(format!("{file}: the car cannot be built on tyres \"{}\": {why}", t.key)))?;
        }
        Ok(())
    }

    fn stands_on(&self, tyres: &TyreSet) -> Result<(), String> {
        let p = self.build(tyres, self.default_occupants());
        let car = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::Car::new(p))).map_err(|e| {
            let said = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()));
            said.unwrap_or_else(|| "no reason given".into())
        })?;
        let still = car.velocity().norm() < 1e-2 && car.angular_velocity().norm() < 1e-2;
        if !(still && car.state().iter().all(|v| v.is_finite())) {
            return Err("it does not come to rest".into());
        }
        Ok(())
    }

    /// The car of this key among the repository's (`assets/cars`): for tests, examples and
    /// tools run from a checkout.
    pub fn of_the_repository(key: &str) -> CarFile {
        let cars = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/cars"));
        CarFile::load(&cars.join(key)).unwrap_or_else(|e| panic!("{e}"))
    }

    /// The car as it comes: its first engine and tyres, its driver alone.
    pub fn params(&self) -> CarParams {
        self.build(&self.physics.tyres[0], self.default_occupants())
    }

    /// The car with these front-seat occupants.
    pub fn params_for(&self, occupants: Occupants) -> Result<CarParams, NoPassengerSeat> {
        let seats = &self.physics.chassis.seats;
        if occupants.passenger && !(seats.contains(&Seat::Left) && seats.contains(&Seat::Right)) {
            return Err(NoPassengerSeat);
        }
        Ok(self.build(&self.physics.tyres[0], occupants))
    }

    /// The car with its driver alone on the tyre set of this key.
    pub fn params_on(&self, tyres: &str) -> Option<CarParams> {
        Some(self.build(self.tyre_set(tyres)?, self.default_occupants()))
    }

    /// Who sits in front when nothing is said.
    pub fn default_occupants(&self) -> Occupants {
        Occupants::driver_only(self.physics.chassis.driver.seat)
    }

    pub fn engine(&self, id: &str) -> Option<&EngineParams> {
        self.physics.engines.iter().find(|e| e.id == id)
    }

    pub fn tyre_set(&self, key: &str) -> Option<&TyreSet> {
        self.physics.tyres.iter().find(|t| t.key == key)
    }

    /// Which of the car's tyre sets is fitted; the first if none of them is.
    pub fn fitted_tyres(&self, p: &CarParams) -> usize {
        self.physics.tyres.iter().position(|t| t.key == p.tyres).unwrap_or(0)
    }

    /// Fit tyre set `i` on both axles, every tyre setting at the set's own values: at the
    /// car's present pressures if the set keeps them, else at its own, which leaves a car
    /// that has the set on as it is.
    pub fn fit_tyres(&self, p: &mut CarParams, i: usize) {
        let set = &self.physics.tyres[i];
        let present = (p.tyre_front.pressure(), p.tyre_rear.pressure());
        if let (true, (Some(front), Some(rear))) = (set.keeps_pressures, present) {
            p.tyre_front = set.front.at_pressure(front);
            p.tyre_rear = set.rear.at_pressure(rear);
        } else if self.fitted_tyres(p) != i {
            p.tyre_front = set.front.clone();
            p.tyre_rear = set.rear.clone();
        } else {
            return;
        }
        p.rim = set.rim.clone();
        p.tyres = set.key.clone();
    }

    fn build(&self, tyres: &TyreSet, occupants: Occupants) -> CarParams {
        let p = &self.physics;
        let n = &p.numerics;
        let axle = |a: &AxleEnd| Axle {
            suspension: a.suspension.clone(),
            static_camber_deg: a.static_camber_deg,
            static_toe_in_deg: a.static_toe_in_deg,
            caster_adjust_deg: a.caster_adjust_deg,
        };
        CarParams {
            max_step: n.max_step,
            n_flex: n.n_flex,
            flex_cap_hz: n.flex_cap_hz,
            modal_damping: n.modal_damping,
            gravity: n.gravity,
            body: Body {
                frame: p.chassis.frame(occupants),
                twist_nodes: p.chassis.twist_nodes.clone(),
                contact: p.chassis.contact.clone(),
            },
            frame_params: p.chassis.sections.clone(),
            wheelbase: p.wheelbase,
            track_front: p.track_front,
            track_rear: p.track_rear,
            front: axle(&p.front),
            rear: axle(&p.rear),
            front_coilover: p.front.springs.clone(),
            rear_coilover: p.rear.springs.clone(),
            front_arb: p.front.anti_roll_bar,
            rear_arb: p.rear.anti_roll_bar,
            tyres: tyres.key.clone(),
            tyre_front: tyres.front.clone(),
            tyre_rear: tyres.rear.clone(),
            rim: tyres.rim.clone(),
            engine: p.engines[0].clone(),
            drive: p.drive.clone(),
            driveline: p.gearbox.clone(),
            brakes: p.brakes.clone(),
            aero: p.aero.clone(),
            steering: p.steering.clone(),
            cross_weight: p.cross_weight,
            start_gear: n.start_gear,
            settle_time: n.settle_time,
        }
    }

    /// What is wrong with the car, as far as it can be told without building it.
    fn faults(&self) -> Vec<Fault> {
        let p = &self.physics;
        let mut bad = Faults(Vec::new());
        // (Not looked at further: what follows takes a time that goes with their number.)
        if p.chassis.nodes.len() > MOST_NODES {
            bad.say(None, format!("chassis: nodes: {}, and it takes {MOST_NODES} at most", p.chassis.nodes.len()));
            return bad.0;
        }
        if p.tyres.len() > MOST_TYRES {
            bad.say(None, format!("tyres: {} sets, and a car has {MOST_TYRES} at most", p.tyres.len()));
            return bad.0;
        }
        if p.engines.is_empty() {
            bad.say(None, "engines: a car needs one".into());
        }
        if p.tyres.is_empty() {
            bad.say(None, "tyres: a car needs a set".into());
        }
        for (what, v) in [("wheelbase", p.wheelbase), ("track_front", p.track_front), ("track_rear", p.track_rear)] {
            if !(v > 0.0 && v.is_finite()) {
                bad.say(None, format!("{what}: {v} is no length"));
            }
        }
        let n = &p.numerics;
        // (The car is let settle step by step when it is built, and driven so: a million steps are minutes, and the game's own
        // step is a millisecond.)
        if !((1e-5..=1e-2).contains(&n.max_step) && n.gravity > 0.0 && n.settle_time >= 0.0 && n.settle_time / n.max_step <= 1e6) {
            bad.say(None, "numerics: max_step is 0.00001 to 0.01, gravity is above 0, and settle_time is no more than a million steps".into());
        }
        for (i, e) in p.engines.iter().enumerate() {
            if p.engines[..i].iter().any(|o| o.id == e.id) {
                bad.say_at(&e.id, At::Second, format!("engines: \"{}\" is there twice", e.id));
            }
            if e.wot.len() < 2 || e.wot.windows(2).any(|w| w[1].0.partial_cmp(&w[0].0) != Some(std::cmp::Ordering::Greater)) {
                bad.say(Some(&e.id), format!("engine \"{}\": wot needs two points or more, by rising rpm", e.id));
            }
        }
        // What the building does not tell: the car stands still with such a figure, and drives wrongly.
        for e in &p.engines {
            let place = format!("engine \"{}\"", e.id);
            let above = [("inertia", e.inertia), ("idle_rpm", e.idle_rpm), ("limiter_rpm", e.limiter_rpm), ("limiter_band", e.limiter_band), ("manifold_tau", e.manifold_tau)];
            bad.signs(Some(&e.id), &place, &above, &[("throttle_flow_k", e.throttle_flow_k)]);
            let Some(t) = &e.turbo else { continue };
            let place = format!("engine \"{}\": turbo", e.id);
            let above = [
                ("rotor_inertia", t.rotor_inertia),
                ("compressor: inlet", t.compressor.inlet),
                ("compressor: outlet", t.compressor.outlet),
                ("turbine: wheel", t.turbine.wheel),
                ("turbine: throat", t.turbine.throat),
                ("wastegate: band", t.wastegate.band),
                ("intake_volume", t.intake_volume),
                ("displacement", t.displacement),
                ("filling", t.filling),
                ("charge_temp", t.charge_temp),
                ("exhaust_temp", t.exhaust_temp),
            ];
            bad.signs(Some(&e.id), &place, &above, &[("wastegate: valve", t.wastegate.valve), ("bearing_drag", t.bearing_drag)]);
            let boost = &t.wastegate.boost;
            if boost.is_empty() || boost.windows(2).any(|w| w[1].0.partial_cmp(&w[0].0) != Some(std::cmp::Ordering::Greater)) {
                bad.say(Some(&e.id), format!("{place}: wastegate: boost needs a point or more, by rising rpm"));
            }
            for (_, p) in boost.iter().filter(|(_, p)| *p < P0) {
                bad.say(Some(&e.id), format!("{place}: wastegate: boost: {p} Pa is below the ambient {P0}"));
            }
            // (The integration follows a decay of up to 2.78 a step.)
            if t.intake_volume > 0.0 && t.stiffness() * n.max_step > 2.0 {
                bad.say(Some(&e.id), format!("{place}: intake_volume is too small for a step of {} s", n.max_step));
            }
            if t.compressor.inlet >= t.compressor.outlet {
                bad.say(Some(&e.id), format!("{place}: compressor: inlet is wider than the outlet"));
            }
            // A slipped decimal in the rotor's inertia shows in the lag alone. (Four times either way: a choice, wide of any shape of wheel.)
            let by_size = t.inertia_by_size();
            if t.rotor_inertia > 0.0 && t.compressor.outlet > 0.0 && t.turbine.wheel > 0.0 && !(0.25..4.0).contains(&(t.rotor_inertia / by_size)) {
                bad.say(Some(&e.id), format!("{place}: rotor_inertia is {}, and wheels of these diameters have about {by_size:.6}", t.rotor_inertia));
            }
            // Many other slips show in what the whole does: with sound figures it holds the pressure named for the speed of the
            // engine's most power.
            let most = e.wot.iter().max_by(|a, b| (a.0 * a.1).total_cmp(&(b.0 * b.1)));
            if let (Some(&(rpm, _)), true) = (most, bad.0.is_empty()) {
                let (p, held) = (t.settled(rpm, n.max_step), t.held(rpm));
                if !((p / held - 1.0).abs() < 0.05) {
                    bad.say(Some(&e.id), format!("{place}: it settles at {p:.0} Pa at {rpm} rpm, and its wastegate is to hold {held:.0}"));
                }
            }
        }
        let g = &p.gearbox;
        let above = [("reverse", g.reverse), ("final_drive", g.final_drive), ("efficiency_indirect", g.efficiency_indirect), ("efficiency_direct", g.efficiency_direct), ("clutch_capacity", g.clutch_capacity), ("constraint_tau", g.constraint_tau)];
        let ratios = g.ratios.iter().map(|r| ("ratios", *r));
        bad.signs(None, "gearbox", &above.into_iter().chain(ratios).collect::<Vec<_>>(), &[("spin_loss", g.spin_loss)]);
        let b = &p.brakes;
        bad.signs(None, "brakes", &[], &[("front_max", b.front_max), ("rear_max", b.rear_max), ("handbrake_max", b.handbrake_max)]);
        if let Some(v) = &b.rear_valve {
            bad.signs(None, "rear_valve", &[("line", v.line)], &[("cut_in", v.cut_in), ("share", v.share), ("cut_in_per_travel", v.cut_in_per_travel)]);
            if v.share > 1.0 {
                bad.say(Some("rear_valve"), format!("rear_valve: share is {}, and it is 1 at most", v.share));
            }
            if v.line > 0.0 && v.cut_in >= v.line && v.cut_in_per_travel == 0.0 {
                bad.say(Some("rear_valve"), format!("rear_valve: it cuts in at {} and the line has {}, so it does nothing", v.cut_in, v.line));
            }
        }
        bad.signs(None, "aero", &[], &[("rho", p.aero.rho), ("cda", p.aero.cda)]);
        for t in &p.tyres {
            for (end, y) in [("front", &t.front), ("rear", &t.rear)] {
                let above = [("fz0", y.fz0), ("mux", y.mux), ("muy", y.muy), ("kx", y.kx), ("ky1", y.ky1), ("carcass_kx", y.carcass_kx), ("carcass_ky", y.carcass_ky), ("width", y.width)];
                bad.signs(Some(&t.key), &format!("tyres \"{}\": {end}", t.key), &above, &[("rolling_resistance", y.rolling_resistance)]);
            }
        }
        for l in &p.chassis.driver.on {
            let (Load::Both(n, kg) | Load::At(n, kg)) = l;
            if *kg < 0.0 {
                bad.say(None, format!("chassis: driver: {kg} kg at \"{n}\""));
            }
        }
        for (i, t) in p.tyres.iter().enumerate() {
            if p.tyres[..i].iter().any(|o| o.key == t.key) {
                bad.say_at(&t.key, At::Second, format!("tyres: \"{}\" is there twice", t.key));
            }
            if ![&t.front, &t.rear].iter().all(|t| t.radius > 0.0 && t.k_radial > 0.0) {
                bad.say(Some(&t.key), format!("tyres \"{}\": radius and k_radial are above 0", t.key));
            }
            // (How far the tyre gives before the rim bears: the crash model divides by it.)
            let give = t.rim.bottoming;
            if !(give > 0.0 && [&t.front, &t.rear].iter().all(|t| give < t.radius)) {
                bad.say(Some(&t.key), format!("tyres \"{}\": rim: bottoming is above 0 and less than the tyre's radius", t.key));
            }
            if t.section.is_some_and(|w| w.is_nan() || w <= 0.0) {
                bad.say(Some(&t.key), format!("tyres \"{}\": section is above 0", t.key));
            }
        }
        if p.gearbox.ratios.is_empty() {
            bad.say(None, "gearbox: ratios: a car needs a gear".into());
        }
        if p.gearbox.direct_gear.is_some_and(|g| g < 1 || g as usize > p.gearbox.ratios.len()) {
            bad.say(None, "gearbox: direct_gear is none of its gears".into());
        }
        let c = &p.chassis;
        if !c.seats.contains(&c.driver.seat) {
            bad.say(None, "chassis: the driver's seat is none of its seats".into());
        }
        if c.masses.iter().filter(|m| matches!(m, Mass::Driver)).count() != 1 {
            bad.say(None, "chassis: masses: Driver stands once among them".into());
        }
        if c.contact.points.len() + c.contact.skin.len() > MAX_CONTACT_PAIRS {
            bad.say(None, format!("chassis: contact: more than {MAX_CONTACT_PAIRS} points and skin points together"));
        }
        for (i, (name, (_, _, z))) in c.nodes.iter().enumerate() {
            if c.nodes[..i].iter().any(|o| o.0 == *name) {
                bad.say_at(&name, At::Second, format!("chassis: node \"{name}\" is there twice"));
            }
            if *z < 0.0 {
                bad.say(Some(name), format!("chassis: node \"{name}\" is on the left: nodes are given for the right (z above 0)"));
            }
            if name.ends_with("_r") || name.ends_with("_l") {
                bad.say(Some(name), format!("chassis: node \"{name}\": _r and _l are the two sides of a pair, no end of a name"));
            }
        }
        for m in &c.masses {
            if let Mass::Both(n, kg, label) | Mass::At(n, kg, label) | Mass::WithDriver(n, kg, label) = m {
                if *kg < 0.0 {
                    bad.say(Some(label), format!("chassis: masses: \"{label}\" at \"{n}\" is {kg} kg"));
                }
            }
        }
        for (what, axle) in [("drive: driven_axle", p.drive.driven_axle), ("brakes: handbrake_axle", p.brakes.handbrake_axle)] {
            if axle > 1 {
                bad.say(None, format!("{what}: {axle}, and it is 0 (front) or 1 (rear)"));
            }
        }
        if let Some(t) = &p.drive.transfer {
            if !(t.ratio > 0.0 && t.final_drive > 0.0 && t.shaft_inertia >= 0.0) {
                bad.say(None, "drive: transfer: ratio and final_drive are above 0, shaft_inertia is not below".into());
            }
            if t.low_range.is_some_and(|l| !(l.ratio > 0.0 && l.efficiency > 0.0 && l.efficiency <= 1.0)) {
                bad.say(None, "drive: transfer: low_range: ratio is above 0, efficiency above 0 and at most 1".into());
            }
        }
        if let Some(why) = p.drive.fault(p.gearbox.crash_box.is_some()) {
            bad.say(None, format!("drive: {why}"));
        }
        if p.steering.assist.is_some_and(|a| !(a.max >= 0.0 && a.full_at > 0.0)) {
            bad.say(None, "steering: assist: full_at is above 0, max is not below".into());
        }
        for (end, axle) in [("front", &p.front), ("rear", &p.rear)] {
            if axle.springs.rubber.is_some_and(|r| !(r.load > 0.0 && axle.springs.rate > 0.0)) {
                bad.say(None, format!("{end} suspension: springs: rubber: load is above 0, and so is the rate under it"));
            }
            if axle.springs.rubber.is_some() && !axle.suspension.on_the_axles_springs() {
                bad.say(None, format!("{end} suspension: springs: rubber: this kind has no spring of the axle's"));
            }
            if axle.anti_roll_bar != 0.0 && axle.suspension.anti_roll_nodes().is_none() {
                bad.say(None, format!("{end} suspension: nothing takes its anti_roll_bar (a DeDion or a SemiTrailing says where in bar_nodes; other kinds may have no bar)"));
            }
            if let Suspension::LeafAxle(la) | Suspension::SteeredLeafAxle(crate::axle::SteeredLeafAxle { axle: la, .. }) = &axle.suspension {
                if !(la.leaf_twist >= 0.0 && la.leaf_twist.is_finite()) {
                    bad.say(None, format!("{end} suspension: leaf_twist is not below 0"));
                }
                if la.leaf_twist > 0.0 && axle.anti_roll_bar != 0.0 {
                    bad.say(None, format!("{end} suspension: leaf_twist and an anti_roll_bar are not taken together"));
                }
            }
            if let Suspension::SteeredLeafAxle(s) = &axle.suspension {
                if let Some(why) = s.knuckles.fault() {
                    bad.say(None, format!("{end} suspension: knuckles: {why}"));
                }
                if end == "rear" && s.knuckles.stop_deg.is_some() {
                    bad.say(None, "rear suspension: knuckles: stop_deg is for the axle that steers".into());
                }
            }
        }
        for (place, on) in self.mounts() {
            if !(3..=8).contains(&on.len()) {
                bad.say(on.first().map(String::as_str), format!("{place}: {} nodes, and it takes 3 to 8", on.len()));
            } else if let Some(at) = on.iter().map(|n| c.place(n)).collect::<Option<Vec<_>>>() {
                let from = at[0];
                let spread = |a: &Vector3<f64>, b: &Vector3<f64>| (a - from).cross(&(b - from)).norm();
                if !at.iter().any(|a| at.iter().any(|b| spread(a, b) > 1e-6)) {
                    bad.say(on.first().map(String::as_str), format!("{place}: its nodes are on one line"));
                }
            }
        }
        for (place, name, form) in self.node_names() {
            if let Some(why) = c.misnamed(name, form) {
                // (The line that has it as the place writes it: `At("NAME"`, `clamp_node: "NAME"`.)
                let field = place.rsplit(' ').next().unwrap_or("").trim_end_matches(':');
                let beside = if matches!(field, "masses" | "driver") { format!("At(\"{name}\"") } else { format!("{field}:") };
                bad.say_at(name, At::Beside(beside), format!("{place} \"{name}\" {why}"));
            }
        }
        bad.0
    }

    /// What is bolted to the body by several nodes, and those.
    fn mounts(&self) -> Vec<(&'static str, &[String])> {
        let d = &self.physics.drive;
        let mut all = vec![("drive: engine_mounts", &d.engine_mounts[..])];
        for (place, f) in [("drive: mount", Some(&d.drive)), ("drive: transfer: mount", d.transfer.as_ref().map(|t| &t.drive)), ("drive: centre: mount", d.centre.as_ref().map(|c| &c.drive))] {
            if let Some(DiffMount::Body(on)) = f.map(|f| &f.mount) {
                all.push((place, on));
            }
        }
        all
    }

    /// Every node named somewhere, where, and in which form.
    fn node_names<'a>(&'a self) -> Vec<(String, &'a str, Named)> {
        let p = &self.physics;
        let c = &p.chassis;
        let mut all: Vec<(String, &'a str, Named)> = Vec::new();
        let mut add = |place: &str, form: Named, names: Vec<&'a str>| all.extend(names.into_iter().map(|n| (place.to_string(), n, form)));
        for m in &c.members {
            let (Member::Pair(a, b, _) | Member::Cross(a, b, _)) = m;
            add("chassis: members:", Named::PairOrCentre, vec![a, b]);
        }
        for q in &c.panels {
            add("chassis: panels:", Named::PairOrCentre, q.iter().map(String::as_str).collect());
        }
        for m in &c.masses {
            match m {
                Mass::Both(n, ..) => add("chassis: masses:", Named::PairOrCentre, vec![n]),
                Mass::At(n, ..) | Mass::WithDriver(n, ..) => add("chassis: masses:", Named::One, vec![n]),
                Mass::Driver => {}
            }
        }
        for l in &c.driver.on {
            match l {
                Load::Both(n, _) => add("chassis: driver:", Named::PairOrCentre, vec![n]),
                Load::At(n, _) => add("chassis: driver:", Named::One, vec![n]),
            }
        }
        add("chassis: twist_nodes:", Named::Pair, c.twist_nodes.iter().map(String::as_str).collect());
        if let Some((a, b)) = &c.torsion_nodes {
            add("chassis: torsion_nodes:", Named::Pair, vec![a, &b[0], &b[1]]);
        }
        add("chassis: contact:", Named::Pair, c.contact.points.iter().map(|q| q.0.as_str()).chain(c.contact.skin.iter().map(|q| q.0.as_str())).collect());
        for (end, axle) in [("front", &p.front), ("rear", &p.rear)] {
            for (field, n) in axle.suspension.node_names() {
                add(&format!("{end} suspension: {field}"), if matches!(field, "windup_node" | "box_node" | "panhard_node") { Named::One } else { Named::Pair }, vec![n]);
            }
        }
        for (place, on) in self.mounts() {
            add(&format!("{place}:"), Named::One, on.iter().map(String::as_str).collect());
        }
        all
    }
}

/// The most nodes a chassis has in its file: the time it takes to build goes with their cube. (The game's own have up to 51.)
const MOST_NODES: usize = 100;
/// The most tyre sets: the car is built and settled on each at the start. (A choice; the game's own have up to two.)
const MOST_TYRES: usize = 20;

/// The format alone, whatever else is in the file.
#[derive(Deserialize)]
struct Head {
    format: u32,
}

/// Whether a text of figures (a line of RON, what `Debug` writes) holds one that is no finite
/// number, outside its quoted words.
pub(crate) fn has_non_finite(text: &str) -> bool {
    let figures = text.split('"').step_by(2);
    figures.flat_map(|t| t.split(|c: char| !(c.is_alphanumeric() || "_+-.".contains(c)))).any(|w| {
        // (As RON has them: `inff64`, `1_000.5`; and what is too large for the game's smaller numbers is none either.)
        let w = w.strip_suffix("f32").or(w.strip_suffix("f64")).unwrap_or(w).replace('_', "");
        w.parse::<f64>().is_ok_and(|v| !(v.abs() <= f64::from(f32::MAX)))
    })
}

/// A line without the comment that ends it; two strokes inside quoted words are none.
fn without_comment(line: &str) -> &str {
    let (mut quoted, mut escaped, mut stroke) = (false, false, false);
    for (i, c) in line.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '/' if !quoted && stroke => return &line[..i - 1],
            _ => {}
        }
        stroke = c == '/' && !quoted;
    }
    line
}

struct Fault {
    /// A word of the file, by which its line is found.
    word: Option<String>,
    at: At,
    what: String,
}

struct Faults(Vec<Fault>);

impl Faults {
    /// The figures of `above` are above 0, those of `not_below` not below.
    fn signs(&mut self, word: Option<&str>, place: &str, above: &[(&str, f64)], not_below: &[(&str, f64)]) {
        for (name, v) in above.iter().filter(|(_, v)| *v <= 0.0) {
            self.say(word, format!("{place}: {name} is {v}, and it is above 0"));
        }
        for (name, v) in not_below.iter().filter(|(_, v)| *v < 0.0) {
            self.say(word, format!("{place}: {name} is {v}, and it is not below 0"));
        }
    }

    fn say(&mut self, word: Option<&str>, what: String) {
        self.0.push(Fault { word: word.map(String::from), at: At::First, what });
    }

    fn say_at(&mut self, word: &str, at: At, what: String) {
        self.0.push(Fault { word: Some(word.into()), at, what });
    }
}

/// Which of the lines with a fault's word is meant.
enum At {
    First,
    Second,
    /// The first that has this too, else the first.
    Beside(String),
}

impl Fault {
    /// Its line in the file's text, from 0.
    fn line(&self, text: &str) -> Option<usize> {
        let word = format!("\"{}\"", self.word.as_ref()?);
        let with: Vec<(usize, &str)> = text.lines().map(|l| l.split("//").next().unwrap_or(l)).enumerate().filter(|(_, l)| l.contains(&word)).collect();
        let chosen = match &self.at {
            At::First => None,
            At::Second => with.get(1),
            At::Beside(field) => with.iter().find(|(_, l)| l.contains(field.as_str())),
        };
        chosen.or(with.first()).map(|(n, _)| *n)
    }
}

/// How a node is named where it is used.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Named {
    /// One node, by its full name: `NAME_r`, `NAME_l`, or a centre node's `NAME`.
    One,
    /// A pair, without its side.
    Pair,
    /// A pair without its side, or a centre node.
    PairOrCentre,
}

impl Chassis {
    /// What is wrong with a node's name where it is wanted in this form.
    fn misnamed(&self, name: &str, form: Named) -> Option<String> {
        let z = |name: &str| self.nodes.iter().find(|(n, _)| n == name).map(|(_, (_, _, z))| *z);
        let base = name.strip_suffix("_r").or_else(|| name.strip_suffix("_l"));
        let sided = base.is_some_and(|b| z(b).is_some_and(|z| z != 0.0));
        match (z(name), form) {
            (None, Named::One) if sided => None,
            (None, _) if sided => Some("is one side of a pair, named here without its side".into()),
            (None, _) => Some("is no node of the chassis".into()),
            (Some(0.0), Named::Pair) => Some("is a node on the centreline, and a pair is wanted".into()),
            (Some(z), Named::One) if z != 0.0 => Some(format!("is a pair, and one node is wanted: \"{name}_r\" or \"{name}_l\"")),
            _ => None,
        }
    }

    /// Where a node is, by its full name.
    fn place(&self, name: &str) -> Option<Vector3<f64>> {
        let (base, side) = match (name.strip_suffix("_r"), name.strip_suffix("_l")) {
            (Some(b), _) => (b, 1.0),
            (_, Some(b)) => (b, -1.0),
            _ => (name, 1.0),
        };
        self.nodes.iter().find(|(n, _)| n == base).map(|(_, (x, y, z))| Vector3::new(*x, *y, side * z))
    }

    /// The frame with these occupants in it.
    pub fn frame(&self, occupants: Occupants) -> FrameDef {
        let mut f = FrameDef { torsion_nodes: self.torsion_nodes.clone(), ..FrameDef::default() };
        for (name, (x, y, z)) in &self.nodes {
            f.node(name, *x, *y, *z);
        }
        for m in &self.members {
            match m {
                Member::Pair(a, b, kind) => f.tube(a, b, *kind),
                Member::Cross(a, b, kind) => f.cross(a, b, *kind),
            }
        }
        for [a, b, c, d] in &self.panels {
            f.panel([a, b, c, d]);
        }
        let other_side = occupants.driver != self.driver.seat;
        for m in &self.masses {
            match m {
                Mass::Both(n, kg, label) => f.mass_sym(n, *kg, label),
                Mass::At(n, kg, label) => f.mass_at(n, *kg, label),
                Mass::WithDriver(n, kg, label) => f.mass_at(&node_on(n, other_side), *kg, label),
                Mass::Driver => {
                    for l in &self.driver.on {
                        match l {
                            Load::Both(n, kg) => f.mass_sym(n, *kg, &self.driver.label),
                            Load::At(n, kg) => f.mass_at(&node_on(n, other_side), *kg, &self.driver.label),
                        }
                    }
                }
            }
        }
        seat_passenger(&mut f, occupants, self.driver.seat, self.driver.on.iter().map(Load::parts));
        f
    }
}

impl Load {
    fn parts(&self) -> (&str, f64) {
        let (Load::Both(n, kg) | Load::At(n, kg)) = self;
        (n, *kg)
    }
}
