//! What the game is told of a car beside its physics: the `game:` part of its file
//! (`assets/cars/<key>/car.ron`, read by `car_files`). Its name and place in the list, the
//! cameras, the sound, the steering wheel, the drawer's rows, the options and its drives in the
//! self-test. What a row, an option or a drive does is here, by what it does; its figures and its
//! words are the car's. The file's form is told in `docs/developing.md` ("A car's folder").

use super::{Axle, CarCamera, EngineVoice};
use crate::tuning::{Group, Tunable};
use crate::vehicle_kinds::{Colour, VehicleSpec, PALETTE};
use m7_physics::car_file::CarFile;
use m7_physics::params::Suspension;
use m7_physics::standing::{Standing, StandingTyre};
use m7_physics::CarParams;
use serde::de::{Deserialize, Deserializer, Error};
use std::collections::BTreeMap;

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Game {
    /// The name shown to the player, with its article.
    pub label: String,
    /// Its place among the cars (the car key, the drawer's row, the self-test; `CarKind::default`
    /// is the one driven at the first start). Cars without one come last, by their keys.
    #[serde(default)]
    pub order: Option<u32>,
    /// It is the car of the files that name none, written before there was a choice of car; its
    /// setups lie in the setups folder itself. (Of a car of the game's: a copy's is passed over,
    /// `CarFolder::extra`.)
    #[serde(default)]
    pub files_without_a_car: bool,
    /// The keys it had in earlier versions. What the game saved under them is its own
    /// (`CarKind::saved`); a player who types one is told that there is no such car.
    #[serde(default)]
    pub earlier_keys: Vec<String>,
    /// What the player reads for an engine, by its id, where that is not the engine's name.
    #[serde(default)]
    pub engine_labels: BTreeMap<String, String>,
    pub camera: CarCamera,
    pub speedometer: Speedometer,
    /// Its top speed [km/h], over which the gamepad's stick is limited (none: the end of its
    /// speedometer).
    #[serde(default)]
    pub top_speed_kmh: Option<f64>,
    pub voice: EngineVoice,
    /// The steering wheel's turn, lock to lock [deg] (none: from the steering gear).
    #[serde(default)]
    pub steering_wheel_deg: Option<f64>,
    /// The road wheels' angle at full lock the autodrive steers by (none: the physics' own).
    #[serde(default)]
    pub autodrive_lock: Option<LockAt>,
    /// The axle whose wheel spin the traction aid watches (none: the driven one, or both behind a centre differential).
    #[serde(default)]
    pub traction_aid: Option<Axle>,
    /// Its colour of the palette, for a car without a paint option (none: its model's).
    #[serde(default, deserialize_with = "colour")]
    pub paint: Option<usize>,
    /// Its own colours, each a name and its sRGB from 0 to 1, driven and parked (none: the palette's, `vehicle_kinds::PALETTE`).
    #[serde(default, deserialize_with = "own_colours")]
    pub own_colours: Vec<Colour>,
    /// How it stands parked (none: nowhere).
    #[serde(default)]
    pub parked: Option<Parked>,
    #[serde(default)]
    pub model: Model,
    /// The setups that come with it, `setups/<name>.json` in its folder, in the list's order.
    #[serde(default)]
    pub setups: Vec<Setup>,
    /// Common drawer rows it does not have, beyond those its physics leaves out
    /// (`tuning::for_car`).
    #[serde(default)]
    pub hidden_rows: Vec<String>,
    /// Common drawer rows with another range on it: name, min, max.
    #[serde(default)]
    pub ranges: Vec<(String, f64, f64)>,
    /// Drawer rows of its own, after the common ones.
    #[serde(default)]
    pub rows: Vec<Row>,
    /// Its options, the drawer's rows under the Car row.
    #[serde(default)]
    pub options: Vec<CarOption>,
    /// Its drives in the self-test, after the run's own (none: none).
    #[serde(default)]
    pub self_test: Option<SelfTest>,
}

/// The most setups that come with a car: each is a file read at the start (a choice; the game's own have up to two).
const MOST_SETUPS: usize = 50;

/// A setup that comes with a car.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    /// Its file's name without `.json`.
    pub name: String,
    /// What it is for, in a few words (`--help` and the tuning server give them).
    #[serde(default)]
    pub about: String,
}

/// A vehicle that stands parked: at the roadside, in the lot, beside the car (`--show-vehicle`). Its
/// figures are those of a car as it stands, unladen [m].
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parked {
    /// Its place among the parked kinds: the roadside's draw goes through them in it. Kinds without
    /// one come last, by their keys.
    #[serde(default)]
    pub order: Option<u32>,
    /// Of a folder without `physics`: the car this is when driven, whose file can be tried for it
    /// (`models::load_over`).
    #[serde(default)]
    pub car: Option<String>,
    /// Length, width without mirrors, height at the roof.
    pub size: (f64, f64, f64),
    pub wheelbase: f64,
    /// Front and rear, tyre centre to tyre centre.
    pub track: (f64, f64),
    /// The tyre's diameter and its section's width.
    pub tyre: (f64, f64),
    /// From the front bumper to the axle.
    pub front_overhang: f64,
    pub ground_clearance: f64,
    /// It is parked at the roadside of the scenes (none: it is not).
    #[serde(default)]
    pub roadside: Option<Roadside>,
    /// It is parked in the lot, this often among those that are (their shares are of their sum).
    #[serde(default)]
    pub lot: Option<f64>,
    /// How many of the palette's first colours it is parked in (none: all).
    #[serde(default)]
    pub colours: Option<usize>,
    /// The most triangles its model may have, parked.
    #[serde(default = "triangles")]
    pub triangles: usize,
    /// Its mirrors, in the body of its model, are above this height: they are no part of its width.
    #[serde(default)]
    pub mirrors_from: Option<f64>,
    /// Of a folder without `physics`: what it weighs and how it holds the ground when it is hit (a car's
    /// own physics says it otherwise).
    #[serde(default)]
    pub standing: Option<Weight>,
}

/// What a vehicle without `physics` is as a body (`m7_physics::standing`), with nobody aboard.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weight {
    /// [kg]
    pub mass: f64,
    /// The front wheels' share of it.
    pub front: f64,
    /// Height of its mass centre [m].
    pub cg_height: f64,
    /// Inertia in yaw about it [kg m²].
    pub yaw_inertia: f64,
    /// What the handbrake holds at each front and each rear wheel [Nm].
    pub handbrake: (f64, f64),
    /// All four alike.
    pub tyre: StandingTyre,
}

/// How a kind is parked at the roadside.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Roadside {
    /// How often it is tried first among the kinds parked there (their shares are of their sum).
    pub share: f64,
    /// The kinds tried after it, in turn, where it has no room: shorter ones, by their folders.
    #[serde(default)]
    pub instead: Vec<String>,
}

fn triangles() -> usize {
    1500
}

/// The longest and the widest vehicle that stands in the lot's bays (length, width) [m]. The bays'
/// colliders are one box for every kind (`layout::PARKED_HALF`), as wide as this and its mirrors and
/// 0.10 m shorter: a vehicle's tail stands on the box's aisle end, 0.48 m into a bay of 5 m, and the
/// longest nose ends 0.18 m short of the kerb.
const LOT_ROOM: (f64, f64) = (4.34, 1.72);

impl Parked {
    pub fn spec(&self) -> VehicleSpec {
        let f = |v: f64| v as f32;
        let (length, width, height) = self.size;
        VehicleSpec {
            length: f(length),
            width: f(width),
            height: f(height),
            wheelbase: f(self.wheelbase),
            track: [f(self.track.0), f(self.track.1)],
            tyre_diameter: f(self.tyre.0),
            tyre_section: f(self.tyre.1),
            overhang: [f(self.front_overhang), f(length) - f(self.wheelbase) - f(self.front_overhang)],
            ground_clearance: f(self.ground_clearance),
        }
    }

    /// It as a body, by its own `standing`.
    pub fn body(&self) -> Option<Standing> {
        let w = self.standing?;
        let half = 0.5 * self.wheelbase;
        let (f, r) = (0.5 * self.track.0, 0.5 * self.track.1);
        Some(Standing {
            mass: w.mass,
            cg: [w.front * self.wheelbase - half, w.cg_height, 0.0],
            yaw_inertia: w.yaw_inertia,
            wheels: [[half, -f], [half, f], [-half, -r], [-half, r]],
            tyres: [w.tyre; 2],
            handbrake: [w.handbrake.0, w.handbrake.1],
        })
    }

    /// What is wrong, each with a word of the file by which its line is found.
    fn faults(&self) -> Vec<(String, String)> {
        let mut bad: Vec<(String, String)> = Vec::new();
        let mut say = |word: &str, what: &str| bad.push((word.into(), format!("parked: {what}")));
        if let Some(w) = &self.standing {
            let t = &w.tyre;
            let above = [w.mass, w.cg_height, w.yaw_inertia, t.radius, t.patch.0, t.patch.1, t.slide.0, t.slide.1];
            let above = above.iter().chain([&t.stiffness.0, &t.stiffness.1, &t.relaxation, &t.rolling]);
            if !above.into_iter().all(|v| v.is_finite() && *v > 0.0) {
                say("standing", "standing: its figures are above 0");
            }
            if !(w.front > 0.0 && w.front < 1.0) {
                say("standing", "standing: front is a share of the mass, between 0 and 1");
            }
            if ![w.handbrake.0, w.handbrake.1].iter().all(|v| v.is_finite() && *v >= 0.0) {
                say("standing", "standing: a handbrake's torque is 0 or more");
            }
        }
        let (l, w, h) = self.size;
        let all = [l, w, h, self.wheelbase, self.track.0, self.track.1, self.tyre.0, self.tyre.1, self.front_overhang, self.ground_clearance];
        if !all.iter().all(|v| v.is_finite() && *v > 0.0) {
            say("parked", "its sizes are above 0");
        }
        if self.wheelbase + self.front_overhang >= l {
            say("wheelbase", "the wheelbase and the front overhang are shorter than the car");
        }
        let share = |s: f64| s.is_finite() && s > 0.0;
        if self.roadside.as_ref().is_some_and(|r| !share(r.share)) {
            say("roadside", "a share is above 0");
        }
        if self.lot.is_some_and(|s| !share(s)) {
            say("lot", "a share is above 0");
        }
        if self.lot.is_some() && (l > LOT_ROOM.0 || w > LOT_ROOM.1) {
            say("lot", &format!("the lot's bays take a vehicle of {} by {} m", LOT_ROOM.0, LOT_ROOM.1));
        }
        if self.colours.is_some_and(|n| n == 0 || n > PALETTE.len()) {
            say("colours", &format!("colours: 1 to {}", PALETTE.len()));
        }
        bad
    }
}

/// The game's part of a folder without `physics`: a vehicle that is only parked.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnlyParked {
    pub label: String,
    /// As `Game::own_colours`.
    #[serde(default, deserialize_with = "own_colours")]
    pub own_colours: Vec<Colour>,
    pub parked: Parked,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct WholeParked {
    format: u32,
    game: OnlyParked,
}

/// Whether a file is of a vehicle that is only parked: it has a `game:` and no `physics:`.
pub fn is_only_parked(text: &str) -> bool {
    use serde::de::IgnoredAny;
    #[derive(serde::Deserialize)]
    struct Parts {
        #[serde(default)]
        physics: Option<IgnoredAny>,
        #[serde(default)]
        game: Option<IgnoredAny>,
    }
    let parts = m7_physics::car_file::notation().from_str::<Parts>(text);
    parts.is_ok_and(|p| p.physics.is_none() && p.game.is_some())
}

impl OnlyParked {
    pub fn read(file: &str, text: &str) -> Result<OnlyParked, String> {
        let whole: WholeParked = m7_physics::car_file::notation()
            .from_str(text)
            .map_err(|e| format!("{file}, line {}: {}", e.span.start.line, e.code))?;
        if whole.format != m7_physics::car_file::FORMAT {
            return Err(format!("{file}: format {}, and this build reads format {}", whole.format, m7_physics::car_file::FORMAT));
        }
        let mut faults = whole.game.parked.faults();
        faults.extend(faults_of_colours(&whole.game.own_colours, Some(&whole.game.parked)));
        if whole.game.parked.standing.is_none() {
            faults.push(("parked".into(), "parked: a vehicle without physics says in `standing` what it weighs".into()));
        }
        if whole.game.label.trim().is_empty() {
            faults.push(("label".into(), "label: a vehicle needs a name".into()));
        }
        told(file, text, faults).map(|()| whole.game)
    }
}

/// The faults as said, each with its line; none: all is well.
fn told(file: &str, text: &str, faults: Vec<(String, String)>) -> Result<(), String> {
    let said = |(word, what): (String, String)| match line_of(text, &word) {
        Some(n) => format!("{file}, line {n}: {what}"),
        None => format!("{file}: {what}"),
    };
    let lines: Vec<String> = faults.into_iter().map(said).collect();
    if lines.is_empty() { Ok(()) } else { Err(lines.join("\n")) }
}

/// The most steps a speedometer's scale may have in a file. (The dial numbers as many of them as fit: `hud::steps_that_fit`.)
pub const MOST_NUMBERS: f32 = 40.0;

/// The speedometer's full scale and the step of its numbers [km/h]. (The rev counter's come from
/// the engine, `CarKind::dials`.)
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Speedometer {
    pub to: f32,
    pub step: f32,
}

/// The road wheels' angle at full lock [deg] with this rack travel [m]; with another it goes with
/// the travel.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockAt {
    pub deg: f64,
    pub rack_travel: f64,
}

impl LockAt {
    /// [rad]
    pub fn on(self, p: &CarParams) -> f64 {
        (self.deg * p.steering.rack_travel / self.rack_travel).to_radians()
    }
}

/// What its model has to have, beyond what every car's has and what its physics and its options
/// ask for (`model_contract::driven`).
#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    #[serde(default)]
    pub needs: Vec<String>,
}

/// A drawer row of the car's own.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub sets: Law,
    pub label: String,
    pub min: f64,
    pub max: f64,
    pub text: String,
}

/// What a row of a car's own sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
pub enum Law {
    /// The pressure of an axle's tyres [bar], by the inflation law of their file.
    TyrePressure(Axle),
    /// The rate of an axle's coil springs at the spring itself [N/m].
    CoilRate(Axle),
    /// The rate of an axle's torsion springs, per wheel [Nm/rad].
    TorsionRate(Axle),
    /// The diameter of the bar welded into the rear twist beam [mm] (0: none).
    BeamBar,
}

/// The torsion rate of an axle's springs [Nm/rad per wheel], if it has such springs.
fn torsion_rate(s: &Suspension) -> Option<f64> {
    match s {
        Suspension::TwinTrailingArm(t) => Some(t.torsion_rate),
        Suspension::SwingAxle(a) => Some(a.torsion_rate),
        _ => None,
    }
}

fn set_torsion_rate(s: &mut Suspension, v: f64) {
    match s {
        Suspension::TwinTrailingArm(t) => t.torsion_rate = v,
        Suspension::SwingAxle(a) => a.torsion_rate = v,
        _ => {}
    }
}

/// The diameter [mm] of the bar in the rear twist beam, read back from the beam's torsion rate.
fn beam_bar(p: &CarParams) -> f64 {
    let beam = p.rear.twist_beam();
    1000.0 * beam.and_then(|t| t.bar_diameter()).unwrap_or(0.0)
}

fn set_beam_bar(p: &mut CarParams, mm: f64) {
    if let Suspension::TwistBeam(t) = &mut p.rear.suspension {
        t.set_bar_diameter(mm / 1000.0);
    }
}

impl Row {
    /// The row as the drawer has it.
    pub fn tunable(&'static self) -> Tunable {
        type Get = fn(&CarParams) -> f64;
        type Set = fn(&mut CarParams, f64);
        let (name, group, rebuild, unit, get, set): (_, _, _, _, Get, Set) = match self.sets {
            Law::TyrePressure(Axle::Front) => (
                "tyre.front.pressure",
                Group::TyresFront,
                false,
                "bar",
                |p| p.tyre_front.pressure().unwrap_or(0.0),
                |p, v| p.tyre_front.inflate(v),
            ),
            Law::TyrePressure(Axle::Rear) => (
                "tyre.rear.pressure",
                Group::TyresRear,
                false,
                "bar",
                |p| p.tyre_rear.pressure().unwrap_or(0.0),
                |p, v| p.tyre_rear.inflate(v),
            ),
            Law::CoilRate(Axle::Front) => (
                "front.coil_spring_rate",
                Group::Springs,
                true,
                "N/m",
                |p| p.front_coilover.spring_rate(),
                |p, v| p.front_coilover.set_spring_rate(v),
            ),
            Law::CoilRate(Axle::Rear) => (
                "rear.coil_spring_rate",
                Group::Springs,
                true,
                "N/m",
                |p| p.rear_coilover.spring_rate(),
                |p, v| p.rear_coilover.set_spring_rate(v),
            ),
            Law::TorsionRate(Axle::Front) => (
                "front.torsion_rate",
                Group::Springs,
                true,
                "Nm/rad",
                |p| torsion_rate(&p.front.suspension).unwrap_or(0.0),
                |p, v| set_torsion_rate(&mut p.front.suspension, v),
            ),
            Law::TorsionRate(Axle::Rear) => (
                "rear.torsion_rate",
                Group::Springs,
                true,
                "Nm/rad",
                |p| torsion_rate(&p.rear.suspension).unwrap_or(0.0),
                |p, v| set_torsion_rate(&mut p.rear.suspension, v),
            ),
            Law::BeamBar => (
                "rear.beam_bar_mm",
                Group::RollAlignment,
                true,
                "mm",
                beam_bar,
                set_beam_bar,
            ),
        };
        let Row { label, min, max, text, .. } = self;
        Tunable { name, label, group, rebuild, unit, min: *min, max: *max, desc: text, get, set }
    }

    /// What the car lacks for it.
    fn lacks(&self, car: &CarFile) -> Option<&'static str> {
        let p = car.params();
        let has = match self.sets {
            Law::TyrePressure(Axle::Front) => car.physics.tyres.iter().all(|t| t.front.pressure().is_some()),
            Law::TyrePressure(Axle::Rear) => car.physics.tyres.iter().all(|t| t.rear.pressure().is_some()),
            Law::CoilRate(Axle::Front) => p.front_coilover.spring_rate() > 0.0,
            Law::CoilRate(Axle::Rear) => p.rear_coilover.spring_rate() > 0.0,
            Law::TorsionRate(Axle::Front) => torsion_rate(&p.front.suspension).is_some(),
            Law::TorsionRate(Axle::Rear) => torsion_rate(&p.rear.suspension).is_some(),
            Law::BeamBar => p.rear.twist_beam().is_some(),
        };
        let want = match self.sets {
            Law::TyrePressure(_) => "an inflation law in each of its tyre sets",
            Law::CoilRate(_) => "coil springs there",
            Law::TorsionRate(_) => "torsion springs there",
            Law::BeamBar => "a twist beam at the rear",
        };
        (!has).then_some(want)
    }
}

/// One option of a car (`options`): a choice the driver makes about the car itself.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CarOption {
    /// What it does.
    pub does: Role,
    /// The drawer row's name.
    pub label: String,
    /// `ShiftAssist` and `Roof`: their two choices, each with the drawer's hover text. (The
    /// others' are the palette's colours, the car's tyre sets and its engines.)
    #[serde(default)]
    pub choices: Vec<(String, String)>,
    /// The drawer's hover text over every choice of the others.
    #[serde(default)]
    pub hover: Option<String>,
    /// `Paint`: how many of the first of the car's colours it can have (none: all).
    #[serde(default)]
    pub colours: Option<usize>,
    /// `Paint`: the colour unless another is chosen (none: the first).
    #[serde(default)]
    pub colour: Option<String>,
    /// `colour`'s place among the car's colours (`Game::read`).
    #[serde(skip)]
    pub first: usize,
    /// `Tyres` and `Engine`: the car keeps the part from one choice of the car to the next; if
    /// not, the part is the setup's.
    #[serde(default)]
    pub kept: bool,
    /// Its key in `car.json` (none: not kept there).
    #[serde(default)]
    pub saved: Option<String>,
    /// The keys it was saved under in earlier versions, read where today's is not there.
    #[serde(default)]
    pub saved_earlier: Vec<String>,
    /// The command-line flag that sets it for one run.
    #[serde(default)]
    pub flag: Option<Flag>,
}

/// What an option does (a car has at most one option of each).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
pub enum Role {
    /// Who changes gear on a gearbox without synchromesh (`SimCar::shift_assist`): choice 0
    /// the car (assisted), 1 the driver.
    ShiftAssist,
    /// The tyre set fitted, of its file's.
    Tyres,
    /// The engine fitted, of its file's.
    Engine,
    /// The body's paint, a `vehicle_kinds::PALETTE` index (`CarKind::paint`).
    Paint,
    /// A roof that opens: choice 0 closed, 1 open (`car_view` draws it, the sunroof key
    /// moves it).
    Roof,
}

/// An option's command-line flag. A flag belongs to the car being driven when it has an
/// option with that flag, else to the first car that has one (`options::check_args`): two cars
/// may share a flag. The command line's table (`cli`) lists and checks every flag from here.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flag {
    /// With its two dashes.
    pub name: String,
    /// What `--help` calls its value (`NAME`, `STATE`); none: the flag alone sets the second
    /// choice.
    #[serde(default)]
    pub value: Option<String>,
    /// `Paint`: a colour's number is taken too.
    #[serde(default)]
    pub by_number: bool,
    /// What it does (lines of the help).
    pub about: String,
    /// What holds when the flag is not given.
    pub default: String,
    /// A whole example command line, without the leading `7m`.
    pub example: String,
}

/// The car's drives in the self-test (`cars::selftest`), each with what it is held to.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelfTest {
    pub launch: Launch,
    /// A gearbox without synchromesh: a change up with the assist, and one down refused.
    #[serde(default)]
    pub crash_gearbox: Option<CrashGearbox>,
    /// Up through all the gears.
    #[serde(default)]
    pub gears: Option<Gears>,
    pub slalom: Slalom,
    pub brake: Brake,
    #[serde(default)]
    pub circle: Option<Circle>,
    /// The speed bump at 30 km/h: where it starts (x) [m] and its time [s]. The kerb at walking
    /// pace comes after it.
    pub bump: (f64, f64),
    /// What the kerb's line says after the drive.
    #[serde(default)]
    pub kerb_note: String,
    /// The underbody's clearance is told over the bump and the kerb, and along a kerb strip.
    #[serde(default)]
    pub underbody: bool,
}

/// Three seconds at full throttle.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Launch {
    /// Run twice, and against what (none: once).
    #[serde(default)]
    pub twice: Option<Twice>,
    /// The least speed at its end [m/s].
    pub least: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
pub enum Twice {
    /// Without the traction aid, then with it.
    TractionAid,
    /// With the 4x4 lever out, then in.
    Transfer,
}

#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CrashGearbox {
    /// The engine's speed at the change up [rpm], and the one in second at the change down.
    pub up_at: f64,
    pub down_at: f64,
}

#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gears {
    /// The engine's speed at each change up [rpm], the throttle, and the speed in top gear that
    /// ends it [km/h].
    pub up_at: f64,
    pub throttle: f64,
    pub top_kmh: f64,
}

/// A weave through the lot's cones.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slalom {
    /// The line's offset at the cones [m] and the speed held [m/s].
    pub offset: f64,
    pub speed: f64,
    /// The way before the first cone [m] and the time it has [s].
    pub run_up: f64,
    pub within: f64,
    /// The most lateral acceleration it may ask [g].
    #[serde(default)]
    pub most_g: Option<f64>,
    /// The rear wheels' camber is told.
    #[serde(default)]
    pub camber: bool,
}

/// A straight stop.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Brake {
    /// Where it starts (x) [m], the speed it brakes from [km/h] and the time to reach it [s].
    pub from_x: f64,
    pub kmh: f64,
    pub within: f64,
    /// The shortest and the longest stop [m].
    pub stop: (f64, f64),
    #[serde(default)]
    pub locking: Locking,
}

/// What is told of the wheels that lock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
pub enum Locking {
    #[default]
    Nothing,
    Which,
    /// Which, in what order and when.
    InOrder,
}

/// Round the lot's circle, 16 m out, the speed rising until the car leaves the line.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Circle {
    /// The speed at the start [m/s], its rise [m/s2] and the most.
    pub speed: (f64, f64, f64),
    pub top_gear: i32,
    pub watch: Watch,
    /// The least lateral acceleration it holds [g].
    pub least_g: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
pub enum Watch {
    /// The inside rear tyre's height off the ground.
    InsideRearLift,
    /// The inside rear wheel's spin.
    InsideRearSpin,
    /// The tail: when it steps out, how far it rises, and the inside rear wheel's spin.
    Tail,
}

/// A colour of these by its name (`-` reads as `_`).
pub fn colour_named(colours: &[Colour], name: &str) -> Option<usize> {
    let name = name.trim().replace('-', "_");
    colours.iter().position(|(n, _)| *n == name)
}

/// The most colours a car has of its own: the palette's number, as a parked one's colour is drawn from that many.
const MOST_COLOURS: usize = PALETTE.len();

fn own_colours<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Colour>, D::Error> {
    let all = Vec::<(String, (f32, f32, f32))>::deserialize(d)?;
    Ok(all.into_iter().map(|(name, (r, g, b))| (name, [r, g, b, 1.0])).collect())
}

/// What is wrong with a car's own colours, each with a word of the file by which its line is found.
fn faults_of_colours(own: &[Colour], parked: Option<&Parked>) -> Vec<(String, String)> {
    let mut bad = Vec::new();
    if own.len() > MOST_COLOURS {
        bad.push(("own_colours".into(), format!("own_colours: at most {MOST_COLOURS}")));
    }
    for (i, (name, c)) in own.iter().enumerate() {
        let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_';
        // (A word of digits alone would read as a number on the command line.)
        if !name.bytes().all(plain) || !name.bytes().any(|b| b.is_ascii_lowercase()) {
            bad.push((name.clone(), format!("own_colours: \"{name}\": a name is small letters, digits and _")));
        }
        if own[..i].iter().any(|(n, _)| n == name) {
            bad.push((name.clone(), format!("own_colours: \"{name}\" is there twice")));
        }
        if !c.iter().all(|v| (0.0..=1.0).contains(v)) {
            bad.push((name.clone(), format!("own_colours: \"{name}\": red, green and blue are from 0 to 1")));
        }
    }
    if !own.is_empty() && parked.is_some_and(|p| p.colours.is_some()) {
        bad.push(("colours".into(), "parked: colours is of the palette; this one has own_colours".into()));
    }
    bad
}

fn colour<'de, D: Deserializer<'de>>(d: D) -> Result<Option<usize>, D::Error> {
    let name = String::deserialize(d)?;
    let known = || PALETTE.map(|(n, _)| n).join(", ");
    colour_named(crate::vehicle_kinds::palette(), &name)
        .map(Some)
        .ok_or_else(|| D::Error::custom(format!("\"{name}\" is no colour of the palette: {}", known())))
}

/// The whole file, for its `game:`.
#[derive(serde::Deserialize)]
struct Whole {
    #[allow(dead_code)]
    format: serde::de::IgnoredAny,
    #[allow(dead_code)]
    physics: serde::de::IgnoredAny,
    game: Option<Game>,
}

impl Game {
    /// The game's part of a car's file, checked against its physics; the error says all that is
    /// wrong, a line for each fault.
    pub fn read(file: &str, text: &str, car: &CarFile) -> Result<Game, String> {
        let whole: Whole = m7_physics::car_file::notation()
            .from_str(text)
            .map_err(|e| format!("{file}, line {}: {}", e.span.start.line, e.code))?;
        let mut game = whole.game.ok_or_else(|| format!("{file}: no game: part (its name, cameras, sound)"))?;
        let own = game.own_colours.clone();
        let colours = if own.is_empty() { crate::vehicle_kinds::palette() } else { &own };
        for o in &mut game.options {
            // (A name that is none of them is among the faults.)
            let named = o.colour.as_ref().and_then(|name| colour_named(colours, name));
            o.first = named.unwrap_or(0);
        }
        told(file, text, game.faults(car)).map(|()| game)
    }

    /// Its top speed [m/s].
    pub fn top_speed(&self) -> f64 {
        self.top_speed_kmh.unwrap_or(f64::from(self.speedometer.to)) / 3.6
    }

    /// What is wrong, each with a word of the file by which its line is found.
    fn faults(&self, car: &CarFile) -> Vec<(String, String)> {
        let mut bad: Vec<(String, String)> = Vec::new();
        let mut say = |word: &str, what: String| bad.push((word.to_string(), what));
        if self.label.trim().is_empty() {
            say("label", "label: a car needs a name".into());
        }
        for id in self.engine_labels.keys().filter(|id| car.engine(id).is_none()) {
            say(id, format!("engine_labels: \"{id}\" is none of its engines"));
        }
        let s = self.speedometer;
        if !(s.step > 0.0 && s.to >= s.step && s.to <= MOST_NUMBERS * s.step) {
            say("speedometer", format!("speedometer: step is above 0, and to is 1 to {MOST_NUMBERS} of them"));
        }
        if self.top_speed_kmh.is_some_and(|v| !(v >= 10.0)) {
            say("top_speed_kmh", "top_speed_kmh: it is at least 10".into());
        }
        if self.steering_wheel_deg.is_some_and(|d| d <= 0.0) {
            say("steering_wheel_deg", "steering_wheel_deg: it is above 0".into());
        }
        if self.autodrive_lock.is_some_and(|l| l.deg <= 0.0 || l.rack_travel <= 0.0) {
            say("autodrive_lock", "autodrive_lock: deg and rack_travel are above 0".into());
        }
        for part in self.model.needs.iter().filter(|p| !crate::model_contract::PARTS.contains(&p.as_str())) {
            say(part, format!("model: \"{part}\" is no part the game knows: {}", crate::model_contract::PARTS.join(", ")));
        }
        if self.parked.as_ref().is_some_and(|p| p.car.is_some()) {
            say("parked", "parked: car is of a folder without physics; this one is that car itself".into());
        }
        if self.parked.as_ref().is_some_and(|p| p.standing.is_some()) {
            say("standing", "parked: standing is of a folder without physics; this one's physics says what it weighs".into());
        }
        for (word, what) in self.parked.iter().flat_map(Parked::faults) {
            say(&word, what);
        }
        for (word, what) in faults_of_colours(&self.own_colours, self.parked.as_ref()) {
            say(&word, what);
        }
        if self.paint.is_some() && !self.own_colours.is_empty() {
            say("paint", "paint: it is of the palette, and this car has own_colours".into());
        }
        if self.setups.len() > MOST_SETUPS {
            say("setups", format!("setups: {}, and a car has {MOST_SETUPS} at most", self.setups.len()));
        }
        for (_, s) in self.setups.iter().enumerate().take(MOST_SETUPS).filter(|(i, s)| self.setups[..*i].iter().any(|o| o.name == s.name)) {
            say(&s.name, format!("setups: \"{}\" is there twice", s.name));
        }
        let common = crate::tuning::common_names();
        for name in self.hidden_rows.iter().chain(self.ranges.iter().map(|(n, ..)| n)) {
            if !common.contains(&name.as_str()) {
                say(name, format!("\"{name}\" is no common row of the drawer"));
            }
        }
        for (name, min, max) in self.ranges.iter().filter(|(_, min, max)| min >= max) {
            say(name, format!("ranges: \"{name}\" goes from {min} to {max}"));
        }
        for (i, r) in self.rows.iter().enumerate() {
            if r.min >= r.max {
                say(&r.label, format!("rows: \"{}\" goes from {} to {}", r.label, r.min, r.max));
            }
            if self.rows[..i].iter().any(|o| o.sets == r.sets) {
                say(&r.label, format!("rows: {:?} is there twice", r.sets));
            }
            if let Some(want) = r.lacks(car) {
                say(&r.label, format!("rows: {:?} needs {want}", r.sets));
            }
        }
        for (i, o) in self.options.iter().enumerate() {
            let before = &self.options[..i];
            for why in o.faults(car, &self.own_colours) {
                say(&o.label, format!("options: \"{}\": {why}", o.label));
            }
            if before.iter().any(|b| b.does == o.does) {
                say(&o.label, format!("options: {:?} is there twice", o.does));
            }
            if o.saved.is_some() && before.iter().any(|b| b.saved == o.saved) {
                say(&o.label, format!("options: \"{}\" is saved under another's key", o.label));
            }
            if let Some(f) = o.flag.as_ref().filter(|f| before.iter().any(|b| b.flag.as_ref().is_some_and(|g| g.name == f.name))) {
                say(&f.name, format!("options: {} is there twice", f.name));
            }
        }
        if self.self_test.as_ref().is_some_and(|t| t.launch.twice == Some(Twice::Transfer)) && car.params().drive.transfer.is_none() {
            say("self_test", "self_test: it has no 4x4 lever".into());
        }
        if self.self_test.as_ref().is_some_and(|t| t.crash_gearbox.is_some()) && car.params().driveline.crash_box.is_none() {
            say("self_test", "self_test: its gearbox has synchromesh".into());
        }
        bad
    }
}

impl CarOption {
    /// `own`: the car's own colours.
    fn faults(&self, car: &CarFile, own: &[Colour]) -> Vec<String> {
        let mut bad = Vec::new();
        let two = matches!(self.does, Role::ShiftAssist | Role::Roof);
        let part = matches!(self.does, Role::Tyres | Role::Engine);
        if two != (self.choices.len() == 2) || (!two && !self.choices.is_empty()) {
            bad.push("choices: ShiftAssist and Roof have two, the others none of their own".into());
        }
        if self.does != Role::Paint && (self.colours.is_some() || self.colour.is_some()) {
            bad.push("colours and colour are a Paint's".into());
        }
        let (all, whose) = if own.is_empty() { (crate::vehicle_kinds::palette(), "no colour of the palette") } else { (own, "none of own_colours") };
        if self.colours.is_some_and(|n| n == 0 || n > all.len()) {
            bad.push(format!("colours: 1 to {}", all.len()));
        } else if let Some(name) = &self.colour {
            let known = || all.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ");
            match colour_named(all, name) {
                None => bad.push(format!("\"{name}\" is {whose}: {}", known())),
                Some(c) if c >= self.colours.unwrap_or(all.len()) => bad.push("colour: it is none of its colours".into()),
                Some(_) => {}
            }
        }
        if self.kept && !part {
            bad.push("kept: Tyres' and Engine's".into());
        }
        if self.saved.as_deref() == Some("car") {
            bad.push("saved: \"car\" is the car chosen".into());
        }
        if part && !self.kept && (self.saved.is_some() || self.flag.is_some()) {
            bad.push("a part that is not kept is the setup's: neither saved nor a flag's".into());
        }
        if self.does == Role::ShiftAssist && car.params().driveline.crash_box.is_none() {
            bad.push("its gearbox has synchromesh".into());
        }
        if let Some(f) = &self.flag {
            let word = f.name.strip_prefix("--").unwrap_or("");
            if word.is_empty() || !word.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
                bad.push(format!("flag \"{}\": two dashes, then small letters", f.name));
            } else if crate::cli::is_the_games(&f.name) {
                bad.push(format!("flag {} is one of the game's own", f.name));
            }
            if f.value.is_none() && !two {
                bad.push(format!("flag {}: it needs a value", f.name));
            }
        }
        bad
    }
}

/// The line, from 1, on which a word stands first (as a string or a field's name).
fn line_of(text: &str, word: &str) -> Option<usize> {
    let (quoted, field) = (format!("\"{word}\""), format!("{word}:"));
    let lines = || text.lines().map(|l| l.trim_start()).enumerate().filter(|(_, l)| !l.starts_with("//"));
    // (The game's part comes after the physics, which may have the same words.)
    let from = lines().find(|(_, l)| l.starts_with("game:")).map_or(0, |(n, _)| n);
    let mut after = lines().skip_while(|(n, _)| *n < from);
    after.find(|(_, l)| l.contains(&quoted) || l.starts_with(&field)).map(|(n, _)| n + 1)
}
