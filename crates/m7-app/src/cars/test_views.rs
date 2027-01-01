//! Typed views of the city car's and the cup hatchback's options, as their tests have
//! always read them: test views only (the game reads and writes every car's options
//! through `options`, by value index).

use super::options::{self, Role};
use super::CarKind;
use crate::sim::Sim;

/// The cup hatchback's tyre sets, in her file's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeperinaTyres {
    Slick,
    Road,
}

impl PeperinaTyres {
    pub const ALL: [PeperinaTyres; 2] = [PeperinaTyres::Slick, PeperinaTyres::Road];
}

/// What holds the run's state still for a test (`super::SUNROOF_TEST_LOCK`). `lock`: alone,
/// for a test that changes it, or whose own cars do not all leave it the same. `share`: side
/// by side, for tests whose cars all do, put down by `car_view::windowless_as` with their
/// options' defaults: every one of them writes the same options and the same cabins' frames.
/// (A test may compare a frame while sharing: the others only write the same again.)
pub struct RunLock(std::sync::RwLock<()>);

impl RunLock {
    pub const fn new() -> RunLock {
        RunLock(std::sync::RwLock::new(()))
    }

    pub fn lock(&self) -> std::sync::LockResult<std::sync::RwLockWriteGuard<'_, ()>> {
        self.0.write()
    }

    pub fn share(&self) -> std::sync::LockResult<std::sync::RwLockReadGuard<'_, ()>> {
        self.0.read()
    }
}

/// The city car's options, kept in `car.json` with the car chosen: whether its gearbox is
/// shifted for the driver (double declutching and matching the revs; on unless turned
/// off), its paint (a `vehicle_kinds::PALETTE` name) and whether its fabric roof is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PieraOptions {
    pub shift_assist: bool,
    pub paint: usize,
    pub sunroof_open: bool,
}

impl Default for PieraOptions {
    fn default() -> Self {
        PieraOptions::from_values(&options::defaults(CarKind::Piera))
    }
}

impl PieraOptions {
    fn at(v: &[usize], role: Role) -> usize {
        v[options::find(CarKind::Piera, role).unwrap()]
    }

    fn from_values(v: &[usize]) -> PieraOptions {
        PieraOptions {
            shift_assist: Self::at(v, Role::ShiftAssist) == 0,
            paint: Self::at(v, Role::Paint),
            sunroof_open: Self::at(v, Role::Roof) == 1,
        }
    }

    fn values(self) -> Vec<usize> {
        let mut v = options::defaults(CarKind::Piera);
        for (role, x) in [
            (Role::ShiftAssist, usize::from(!self.shift_assist)),
            (Role::Paint, self.paint),
            (Role::Roof, usize::from(self.sunroof_open)),
        ] {
            v[options::find(CarKind::Piera, role).unwrap()] = x;
        }
        v
    }
}

/// The saved options (the defaults for anything missing or unreadable). A paint outside
/// the city car's period colours (`vehicle_kinds::CLASSIC_COLOURS`) is not taken.
pub fn load_options_from(path: &std::path::Path) -> PieraOptions {
    PieraOptions::from_values(&options::load_from(path, CarKind::Piera))
}

pub fn save_options_to(path: &std::path::Path, o: PieraOptions) -> Result<(), String> {
    options::save_to(path, CarKind::Piera, &o.values())
}

/// The city car's options for this run: the saved ones (not in tool runs), then
/// `--paint NAME`, `--no-shift-assist` and `--sunroof open|closed` for this run only.
pub fn options_from_args(args: &[String], tool_run: bool) -> PieraOptions {
    PieraOptions::from_values(&options::from_args(
        args,
        tool_run,
        CarKind::Piera,
        CarKind::Piera,
    ))
}

/// The city car's options as they stand in this run (`options::now`): who changes gear
/// is the sim's, the paint and the roof are the drawn car's.
pub fn piera_options_now(sim: &Sim) -> PieraOptions {
    PieraOptions::from_values(&options::now(CarKind::Piera, &sim.cars[0]))
}

/// One of the city car's period paints by name, as its flag takes it.
pub fn paint_by_name(name: &str) -> Option<usize> {
    named(CarKind::Piera, Role::Paint, name)
}

/// The fabric roof's state by name: `open` or `closed`.
pub fn sunroof_by_name(name: &str) -> Option<bool> {
    named(CarKind::Piera, Role::Roof, name).map(|c| c == 1)
}

/// A livery by palette index or name (`-` reads as `_`).
pub fn livery_by_name(name: &str) -> Option<usize> {
    named(CarKind::Peperina, Role::Paint, name)
}

fn named(kind: CarKind, role: Role, name: &str) -> Option<usize> {
    kind.options()[options::find(kind, role).unwrap()].parse(kind, name)
}

pub fn piera_colour() -> usize {
    options::paint(CarKind::Piera).unwrap()
}

pub fn set_piera_paint(colour: usize) {
    options::set_stored(
        CarKind::Piera,
        options::find(CarKind::Piera, Role::Paint).unwrap(),
        colour,
    );
}

pub fn piera_sunroof_open() -> bool {
    options::roof_open(CarKind::Piera).unwrap()
}

pub fn set_piera_sunroof(open: bool) {
    options::set_stored(
        CarKind::Piera,
        options::find(CarKind::Piera, Role::Roof).unwrap(),
        usize::from(open),
    );
}

/// The cup hatchback's options, kept in `car.json` with the car chosen: its tyres, its
/// engine (a `CarKind::engines` code) and its livery (a `vehicle_kinds::PALETTE` index).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeperinaOptions {
    pub tyres: PeperinaTyres,
    pub engine: &'static str,
    pub livery: usize,
}

impl Default for PeperinaOptions {
    fn default() -> Self {
        PeperinaOptions::from_values(&options::defaults(CarKind::Peperina))
    }
}

impl PeperinaOptions {
    fn from_values(v: &[usize]) -> PeperinaOptions {
        let at = |role| v[options::find(CarKind::Peperina, role).unwrap()];
        PeperinaOptions {
            tyres: PeperinaTyres::ALL[at(Role::Tyres)],
            engine: CarKind::Peperina.engines()[at(Role::Engine)].0,
            livery: at(Role::Paint),
        }
    }

    fn values(self) -> Vec<usize> {
        let mut v = options::defaults(CarKind::Peperina);
        for (role, x) in [
            (
                Role::Tyres,
                PeperinaTyres::ALL.iter().position(|s| *s == self.tyres).unwrap(),
            ),
            (
                Role::Engine,
                CarKind::Peperina
                    .engines()
                    .iter()
                    .position(|(c, _)| *c == self.engine)
                    .unwrap(),
            ),
            (Role::Paint, self.livery),
        ] {
            v[options::find(CarKind::Peperina, role).unwrap()] = x;
        }
        v
    }
}

/// The saved cup hatchback options (the defaults for anything missing or unreadable).
pub fn load_peperina_options_from(path: &std::path::Path) -> PeperinaOptions {
    PeperinaOptions::from_values(&options::load_from(path, CarKind::Peperina))
}

pub fn save_peperina_options_to(path: &std::path::Path, o: PeperinaOptions) -> Result<(), String> {
    options::save_to(path, CarKind::Peperina, &o.values())
}

/// The cup hatchback's options as they stand in this run (to save them): the tyres and
/// engine the sim fits to it, the livery the drawn car's.
pub fn peperina_options_now(sim: &Sim) -> PeperinaOptions {
    PeperinaOptions::from_values(&options::now(CarKind::Peperina, &sim.cars[0]))
}

/// The cup hatchback's options for this run: the saved ones (not in tool runs), then
/// `--livery N|NAME`, `--tyres slick|road` and `--engine 1.6c|1.6f` for this run only.
/// Unknown values are reported (in words that fit `kind`, the car of this run) and
/// ignored.
pub fn peperina_options_from_args(args: &[String], tool_run: bool, kind: CarKind) -> PeperinaOptions {
    PeperinaOptions::from_values(&options::from_args(
        args,
        tool_run,
        CarKind::Peperina,
        kind,
    ))
}
