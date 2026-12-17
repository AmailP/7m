//! Typed views of the city car's and the cup hatchback's options, as their tests have
//! always read them: test views only (the game reads and writes every car's options
//! through `options`, by value index).

use super::options::{self, Role};
use super::CarKind;
use crate::sim::Sim;
use m7_physics::cars::cup_hatchback::TyreSet as CupTyres;

/// The city car's options, kept in `car.json` with the car chosen: whether its gearbox is
/// shifted for the driver (double declutching and matching the revs; on unless turned
/// off), its paint (a `vehicles::PALETTE` name) and whether its fabric roof is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CityOptions {
    pub shift_assist: bool,
    pub paint: usize,
    pub sunroof_open: bool,
}

impl Default for CityOptions {
    fn default() -> Self {
        CityOptions::from_values(&options::defaults(CarKind::CityCar))
    }
}

impl CityOptions {
    fn at(v: &[usize], role: Role) -> usize {
        v[options::find(CarKind::CityCar, role).unwrap()]
    }

    fn from_values(v: &[usize]) -> CityOptions {
        CityOptions {
            shift_assist: Self::at(v, Role::ShiftAssist) == 0,
            paint: Self::at(v, Role::Paint),
            sunroof_open: Self::at(v, Role::Roof) == 1,
        }
    }

    fn values(self) -> Vec<usize> {
        let mut v = options::defaults(CarKind::CityCar);
        for (role, x) in [
            (Role::ShiftAssist, usize::from(!self.shift_assist)),
            (Role::Paint, self.paint),
            (Role::Roof, usize::from(self.sunroof_open)),
        ] {
            v[options::find(CarKind::CityCar, role).unwrap()] = x;
        }
        v
    }
}

/// The saved options (the defaults for anything missing or unreadable). A paint outside
/// the city car's period colours (`vehicles::CLASSIC_COLOURS`) is not taken.
pub fn load_options_from(path: &std::path::Path) -> CityOptions {
    CityOptions::from_values(&options::load_from(path, CarKind::CityCar))
}

pub fn save_options_to(path: &std::path::Path, o: CityOptions) -> Result<(), String> {
    options::save_to(path, CarKind::CityCar, &o.values())
}

/// The city car's options for this run: the saved ones (not in tool runs), then
/// `--paint NAME`, `--no-shift-assist` and `--sunroof open|closed` for this run only.
pub fn options_from_args(args: &[String], tool_run: bool) -> CityOptions {
    CityOptions::from_values(&options::from_args(
        args,
        tool_run,
        CarKind::CityCar,
        CarKind::CityCar,
    ))
}

/// The city car's options as they stand in this run (`options::now`): who changes gear
/// is the sim's, the paint and the roof are the drawn car's.
pub fn city_options_now(sim: &Sim) -> CityOptions {
    CityOptions::from_values(&options::now(CarKind::CityCar, sim))
}

pub fn city_car_colour() -> usize {
    options::paint(CarKind::CityCar).unwrap()
}

pub fn set_city_paint(colour: usize) {
    options::set_stored(
        CarKind::CityCar,
        options::find(CarKind::CityCar, Role::Paint).unwrap(),
        colour,
    );
}

pub fn city_sunroof_open() -> bool {
    options::roof_open(CarKind::CityCar).unwrap()
}

pub fn set_city_sunroof(open: bool) {
    options::set_stored(
        CarKind::CityCar,
        options::find(CarKind::CityCar, Role::Roof).unwrap(),
        usize::from(open),
    );
}

/// The cup hatchback's options, kept in `car.json` with the car chosen: its tyres, its
/// engine (a `CarKind::engines` code) and its livery (a `vehicles::PALETTE` index).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CupOptions {
    pub tyres: CupTyres,
    pub engine: &'static str,
    pub livery: usize,
}

impl Default for CupOptions {
    fn default() -> Self {
        CupOptions::from_values(&options::defaults(CarKind::CupHatchback))
    }
}

impl CupOptions {
    fn from_values(v: &[usize]) -> CupOptions {
        let at = |role| v[options::find(CarKind::CupHatchback, role).unwrap()];
        CupOptions {
            tyres: CupTyres::ALL[at(Role::Tyres)],
            engine: CarKind::CupHatchback.engines()[at(Role::Engine)].0,
            livery: at(Role::Paint),
        }
    }

    fn values(self) -> Vec<usize> {
        let mut v = options::defaults(CarKind::CupHatchback);
        for (role, x) in [
            (
                Role::Tyres,
                CupTyres::ALL.iter().position(|s| *s == self.tyres).unwrap(),
            ),
            (
                Role::Engine,
                CarKind::CupHatchback
                    .engines()
                    .iter()
                    .position(|(c, _)| *c == self.engine)
                    .unwrap(),
            ),
            (Role::Paint, self.livery),
        ] {
            v[options::find(CarKind::CupHatchback, role).unwrap()] = x;
        }
        v
    }
}

/// The saved cup hatchback options (the defaults for anything missing or unreadable).
pub fn load_cup_options_from(path: &std::path::Path) -> CupOptions {
    CupOptions::from_values(&options::load_from(path, CarKind::CupHatchback))
}

pub fn save_cup_options_to(path: &std::path::Path, o: CupOptions) -> Result<(), String> {
    options::save_to(path, CarKind::CupHatchback, &o.values())
}

/// The cup hatchback's options as they stand in this run (to save them): the tyres and
/// engine the sim fits to it, the livery the drawn car's.
pub fn cup_options_now(sim: &Sim) -> CupOptions {
    CupOptions::from_values(&options::now(CarKind::CupHatchback, sim))
}

/// The cup hatchback's options for this run: the saved ones (not in tool runs), then
/// `--livery N|NAME`, `--tyres slick|road` and `--engine 1.6c|1.6f` for this run only.
/// Unknown values are reported (in words that fit `kind`, the car of this run) and
/// ignored.
pub fn cup_options_from_args(args: &[String], tool_run: bool, kind: CarKind) -> CupOptions {
    CupOptions::from_values(&options::from_args(
        args,
        tool_run,
        CarKind::CupHatchback,
        kind,
    ))
}
