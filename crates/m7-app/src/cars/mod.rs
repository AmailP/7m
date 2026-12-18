//! The cars a player can drive, and what the app needs to know about each beyond its
//! physics (`m7_physics::cars`): its name, contact outline, camera positions, dials, engine
//! note, steering-wheel turns, the engines it can take, its setups, its options and how it
//! is drawn.
//!
//! Each car is one descriptor (`CarDef`), built in the car's own file (`roadster`,
//! `hatchback_4x4`, `city_car`, `cup_hatchback`, `saloon`, `bus`, with its part of the self-test in
//! its own folder) and listed in `CarKind::def`'s table; the rest of the game asks the descriptor,
//! never which car it is. `AGENTS.md` ("Adding a car") lists what a new car takes.
//!
//! The choice is saved in `car.json` next to `graphics.json` (see `paths`) when made in the
//! game (drawer row or the car key); `--car` (and the web page's `?car=`) applies to one
//! run only, as `--quality` does. Tool runs (`--screenshot`, `--bench`, `--selftest`)
//! never read or write it. The cars' options (`options`) are kept in the same file.

mod bus;
mod city_car;
mod cup_hatchback;
mod hatchback_4x4;
pub mod options;
mod roadster;
mod saloon;
#[cfg(test)]
mod test_views;

use crate::contact::CarShape;
use crate::vehicles::VehicleKind;
use m7_physics::engine::EngineParams;
use m7_physics::CarParams;

#[cfg(test)]
pub use bus::cabin as bus_cabin;
#[cfg(test)]
pub use city_car::{paint_by_name, sunroof_by_name};
#[cfg(test)]
pub use cup_hatchback::livery_by_name;
#[cfg(test)]
pub use saloon::cabin as saloon_cabin;
#[cfg(test)]
pub use test_views::{
    city_car_colour, city_options_now, city_sunroof_open, cup_options_from_args, cup_options_now,
    load_cup_options_from, load_options_from, options_from_args, save_cup_options_to,
    save_options_to, set_city_paint, set_city_sunroof, CityOptions, CupOptions,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CarKind {
    /// The open-wheel roadster (spaceframe, de Dion rear, rear drive).
    #[default]
    Roadster,
    /// The small 1980s hatchback with part-time four-wheel drive (unibody, struts in
    /// front, a leaf-sprung rigid axle behind, front drive with a lever for the rear).
    Hatchback4x4,
    /// The small rear-engined city car of the 1960s (unibody, a transverse leaf in front,
    /// semi-trailing arms behind, an air-cooled twin and a four-speed gearbox without
    /// synchromesh).
    CityCar,
    /// The five-door front-drive supermini of about 2000 prepared for club circuit racing
    /// (unibody with a roll cage, struts in front, a twist-beam rear axle, an open
    /// differential, slicks).
    CupHatchback,
    /// The mid-size three-box family saloon of the mid 1970s (unibody, a V6 in front, four
    /// speeds, rear drive, double wishbones in front, a rigid rear axle on four links with
    /// an open differential).
    Saloon,
    /// The forward-control bus of the early 1960s with a row of side windows (unibody, an
    /// air-cooled flat four behind the rear axle, four speeds, twin trailing arms on
    /// torsion leaves in front, swing half-axles with reduction gears in the hubs on
    /// torsion bars behind, an open differential).
    Bus,
}

/// The car of files written before there was a choice of car (a setup or a recording
/// without a `car`; the setups folder itself): the first, the roadster.
pub const ORIGINAL: CarKind = CarKind::Roadster;

/// The descriptors, in `CarKind::ALL`'s order (the car key and the drawer's Car row go
/// round them in this order; the self-test runs them in it).
static TABLE: [&CarDef; CarKind::ALL.len()] = [
    &roadster::DEF,
    &hatchback_4x4::DEF,
    &city_car::DEF,
    &cup_hatchback::DEF,
    &saloon::DEF,
    &bus::DEF,
];

/// Everything the game knows about one car beyond its physics.
pub struct CarDef {
    pub kind: CarKind,
    /// The name in `car.json`, `--car`, setups, recordings and the control channel.
    pub key: &'static str,
    /// The name shown to the player.
    pub label: &'static str,
    /// Its default setup (`m7_physics::cars`).
    pub params: fn() -> CarParams,
    /// The engines it can take: (code, label). The first is its default; a car with one
    /// engine has no engine swap.
    pub engines: &'static [(&'static str, &'static str)],
    /// One of its engines by code (None: not one of its engines).
    pub engine: fn(&str) -> Option<EngineParams>,
    /// Its engines as named in the message for an unknown code (`CarKind::engine`).
    pub engine_hint: &'static str,
    /// Its choice of tyre sets (None: one set).
    pub tyre_sets: Option<TyreSets>,
    /// The contact outline (`contact`) for the parameters fitted.
    pub shape: fn(&CarParams) -> &'static CarShape,
    /// Where the cameras sit.
    pub camera: fn() -> CarCamera,
    /// The speedometer's full scale and its numbered step [km/h] (the rev counter's come
    /// from the engine, `CarKind::dials`).
    pub speedo: (f32, f32),
    /// The synthesised engine note.
    pub voice: EngineVoice,
    /// Steering-wheel rotation lock to lock [deg] for the parameters fitted.
    pub wheel_turn: fn(&CarParams) -> f64,
    /// The road-wheel angle at full lock the autodrive steers by [rad] (None: the physics'
    /// own, `Car::info().full_lock_deg`).
    pub autodrive_full_lock: Option<fn(&CarParams) -> f64>,
    /// Its own folder in the setups folder (None: the folder itself).
    pub setups_subdir: Option<&'static str>,
    /// Its built-in setups: (name, JSON text).
    pub builtin_setups: &'static [(&'static str, &'static str)],
    /// How it is drawn (`car_view`).
    pub body: crate::car_view::Body,
    /// Its palette colour (`vehicles::PALETTE`) when drawn from a vehicle model without a
    /// paint option of its own (None: its paint option's, or its own model's).
    pub paint: Option<usize>,
    /// The tyre its wheels are drawn as, (radius, section width) [m] (None: the vehicle
    /// model's wheels, which are the physics' size).
    pub drawn_tyre: Option<fn(&CarParams) -> (f32, f32)>,
    /// The axle whose wheel spin the traction aid watches.
    pub traction_axle: Axle,
    /// The tunables only it has (`tuning::all` adds them after the common ones, in the
    /// table's order; shared ones such as `tuning::pressure_tunables` are built by the
    /// same function for every car that has them).
    pub tunables: fn() -> Vec<crate::tuning::Tunable>,
    /// Common tunables it does not have beyond those `tuning::for_car` leaves out by its
    /// parameters (its suspension, gearbox and differentials).
    pub hidden_tunables: &'static [&'static str],
    /// Tunables whose allowed range differs on it: (name, min, max).
    pub tunable_ranges: &'static [(&'static str, f64, f64)],
    /// Its options (`options`): the drawer's rows under the Car row, in this order.
    pub options: &'static [options::CarOption],
    /// Its part of the self-test (None: the run's own lines, the roadster's).
    pub selftest: Option<fn(&mut crate::sim::Sim, &mut crate::selftest::Checker, CarKind)>,
}

/// A car's choice of tyre sets (`CarDef::tyre_sets`, `tuning::TyreChoice`): fitted parts
/// like the engine, kept in a setup as `"tyres"`.
pub struct TyreSets {
    /// Each set's key in setups, `car.json` and on the control channel, in order (the
    /// first is on its default setup).
    pub keys: &'static [&'static str],
    /// A set's name shown to the player.
    pub name: fn(usize) -> &'static str,
    /// The set on these parameters.
    pub on: fn(&CarParams) -> usize,
    /// Fit a set to these parameters.
    pub fit: fn(&mut CarParams, usize),
}

/// An axle: the front wheels are 0 and 1, the rear 2 and 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axle {
    Front,
    Rear,
}

impl Axle {
    pub fn wheels(self) -> std::ops::Range<usize> {
        match self {
            Axle::Front => 0..2,
            Axle::Rear => 2..4,
        }
    }
}

/// Where the cameras sit, in the chassis frame (X forward, Y up, Z right) [m].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarCamera {
    /// Chase: this far behind the car and this high above its origin ...
    pub chase_back: f32,
    pub chase_up: f32,
    /// ... looking at this height over the car (and `chase_ahead` ahead of it).
    pub chase_look: f32,
    pub chase_ahead: f32,
    /// Cockpit: the driver's eyes.
    pub eye: [f32; 3],
}

/// The HUD's dials: the rev counter's full scale and red line [rpm], the speedometer's full
/// scale and its numbered step [km/h], and the number of forward gears.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dials {
    pub tacho_max: f32,
    pub redline: f32,
    pub speedo_max: f32,
    pub speedo_major: f32,
    pub gears: i32,
}

/// The synthesised engine note (`audio`): weights of the firing frequency and its second
/// and third harmonics (a four-cylinder's 2nd, 4th and 6th crank orders; the firing
/// frequency itself comes from the engine's cylinders and firing angles,
/// `audio::firing_order`) and of the half order (the lumpy burble), the hardening with
/// load, the intake hiss, the overall volume, and the weight of the separate exhaust
/// pulses (each firing rings the exhaust and dies away before the next: what makes a
/// slow-firing engine a thrum of beats and not a hum).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineVoice {
    pub orders: [f32; 4],
    pub edge: f32,
    pub hiss: f32,
    pub volume: f32,
    pub pulse: f32,
}

/// Steering-wheel turn from the steering gear: rack travel each way over rack per radian
/// of steering wheel [deg lock to lock].
pub fn wheel_turn_from_rack(p: &CarParams) -> f64 {
    (2.0 * p.steering.rack_travel / p.steering.rack_per_rad.abs()).to_degrees()
}

impl CarKind {
    pub const ALL: [CarKind; 6] = [
        CarKind::Roadster,
        CarKind::Hatchback4x4,
        CarKind::CityCar,
        CarKind::CupHatchback,
        CarKind::Saloon,
        CarKind::Bus,
    ];

    /// The car's descriptor.
    pub fn def(self) -> &'static CarDef {
        TABLE[self as usize]
    }

    /// The name in `car.json`, `--car` and the control channel.
    pub fn key(self) -> &'static str {
        self.def().key
    }

    /// The name shown to the player.
    pub fn label(self) -> &'static str {
        self.def().label
    }

    /// `roadster`, `hatchback-4x4`, `city-car`, `cup-hatchback`, `saloon`, `bus` (also with
    /// `_` or a space).
    pub fn parse(s: &str) -> Option<CarKind> {
        let s = s.trim().to_lowercase().replace(['_', ' '], "-");
        CarKind::ALL.into_iter().find(|k| k.key() == s)
    }

    /// The next car (the car key cycles through them).
    pub fn next(self) -> CarKind {
        let i = CarKind::ALL.iter().position(|k| *k == self).unwrap_or(0);
        CarKind::ALL[(i + 1) % CarKind::ALL.len()]
    }

    /// Whether this is the car of files written before there was a choice (`ORIGINAL`).
    pub fn is_original(self) -> bool {
        self == ORIGINAL
    }

    /// The car's default setup.
    pub fn params(self) -> CarParams {
        (self.def().params)()
    }

    /// The engines the car can take: (code, label). The first is its default; a car with
    /// one engine has no engine swap.
    pub fn engines(self) -> &'static [(&'static str, &'static str)] {
        self.def().engines
    }

    /// Whether the engine key and the drawer's engine row do anything.
    pub fn engine_swap(self) -> bool {
        self.engines().len() > 1
    }

    /// One of the car's engines by code.
    pub fn engine(self, code: &str) -> Result<EngineParams, String> {
        let d = self.def();
        (d.engine)(code).ok_or_else(|| {
            if self.engine_swap() {
                format!("unknown engine '{code}': use {}", d.engine_hint)
            } else {
                format!(
                    "the {} has one engine ({}), not '{code}'",
                    d.label, d.engine_hint
                )
            }
        })
    }

    /// The contact outline (`contact`) on its default setup (`CarDef::shape` follows the
    /// parameters fitted: the cup hatchback's tyres).
    pub fn shape(self) -> &'static CarShape {
        (self.def().shape)(&self.params())
    }

    pub fn camera(self) -> CarCamera {
        (self.def().camera)()
    }

    /// The dials, from the car's default engine and gearbox: the rev counter's full scale
    /// is the limiter plus 400 rpm rounded up to a thousand, its red line 300 rpm under the
    /// limiter (the roadster: 8000 and 7300 as on its dash, for either engine).
    pub fn dials(self) -> Dials {
        let p = self.params();
        let lim = p.engine.limiter_rpm as f32;
        let (speedo_max, speedo_major) = self.def().speedo;
        Dials {
            tacho_max: ((lim + 400.0) / 1000.0).ceil() * 1000.0,
            redline: lim - 300.0,
            speedo_max,
            speedo_major,
            gears: p.driveline.ratios.len() as i32,
        }
    }

    pub fn voice(self) -> EngineVoice {
        self.def().voice
    }

    /// Steering-wheel rotation lock to lock [deg].
    pub fn wheel_turn_deg(self, p: &CarParams) -> f64 {
        (self.def().wheel_turn)(p)
    }

    /// The car's own folder in the setups folder (the roadster's setups are the folder
    /// itself, as before there was a second car).
    pub fn setups_subdir(self) -> Option<&'static str> {
        self.def().setups_subdir
    }

    /// The vehicle model it is drawn from (`vehicles`), and in which palette colour; None:
    /// its own model (`car_view`).
    pub fn prop(self) -> Option<(VehicleKind, usize)> {
        match self.def().body {
            crate::car_view::Body::Vehicle(kind, _) => Some((kind, self.paint())),
            crate::car_view::Body::Own(_) => None,
        }
    }

    /// Its paint for this run: its paint option's (`options::Role::Paint`), else its own.
    pub fn paint(self) -> usize {
        options::paint(self)
            .or(self.def().paint)
            .unwrap_or_default()
    }

    /// The gearbox has no synchromesh (`m7_physics::driveline::CrashBox`).
    pub fn crash_box(self) -> bool {
        self.params().driveline.crash_box.is_some()
    }

    /// The car has a part-time transfer (a 4x4 lever).
    pub fn has_transfer(self) -> bool {
        self.params().drive.transfer.is_some()
    }
}

/// `car.json`, next to `graphics.json`.
pub fn file() -> std::path::PathBuf {
    crate::paths::dirs().config.join("car.json")
}

pub fn to_json(kind: CarKind) -> String {
    serde_json::json!({ "car": kind.key() }).to_string() + "\n"
}

pub fn from_json(text: &str) -> Option<CarKind> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    CarKind::parse(v["car"].as_str()?)
}

/// The saved choice (None: never chosen, or unreadable).
pub fn load_saved_from(path: &std::path::Path) -> Option<CarKind> {
    from_json(&crate::store::read_to_string(path).ok()?)
}

/// Save the car chosen; the file's other entries (the options) are kept.
pub fn save_to(path: &std::path::Path, kind: CarKind) -> Result<(), String> {
    save_entry(path, "car", serde_json::json!(kind.key()))
}

/// Set one entry of `car.json`, keeping the others (a missing or unreadable file starts
/// afresh).
fn save_entry(path: &std::path::Path, key: &str, value: serde_json::Value) -> Result<(), String> {
    if let Some(d) = path.parent() {
        let _ = crate::store::create_dir_all(d);
    }
    let mut doc = crate::store::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| serde_json::json!({}));
    doc[key] = value;
    let text = if doc.as_object().is_some_and(|m| m.len() == 1 && key == "car") {
        // (The car alone: the file as it always was.)
        to_json(CarKind::parse(doc["car"].as_str().unwrap_or("")).unwrap_or_default())
    } else {
        doc.to_string() + "\n"
    };
    crate::store::write(path, &text).map_err(|e| format!("cannot save {}: {e}", path.display()))
}

/// A roof that opens (`options::Role::Roof`) on a car of `kind` opens or closes (true; the
/// car's own control, `input::car_control`); a car without one: nothing changes (false).
pub fn toggle_sunroof(kind: CarKind) -> bool {
    options::toggle_roof(kind)
}

/// Tests that change the run's option store (open and close the roof, repaint) take this
/// first (the state is the run's, not a test's).
#[cfg(test)]
pub static SUNROOF_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Whether a car of `kind` has a roof that opens (`options::Role::Roof`: the city car's
/// fabric roof): the car's own control works it (`has_own_control`).
pub fn has_sunroof(kind: CarKind) -> bool {
    options::find(kind, options::Role::Roof).is_some()
}

/// Whether a car of `kind` has a control of its own (one key, the gamepad's d-pad left,
/// the touch layer's ROOF button, `input::car_control`): a roof that opens or a 4x4 lever.
pub fn has_own_control(kind: CarKind) -> bool {
    has_sunroof(kind) || kind.has_transfer()
}

/// What the touch layer's button for the car's own control says: ROOF for a roof that
/// opens, 4x4 for the lever (the roof first, as `input::car_control` takes it); none on a
/// car without one.
pub fn own_control_label(kind: CarKind) -> Option<&'static str> {
    if has_sunroof(kind) {
        Some("ROOF")
    } else if kind.has_transfer() {
        Some("4x4")
    } else {
        None
    }
}

/// The car for this run: `--car` (this run only), else the saved choice (not in tool
/// runs), else the roadster. Unknown `--car` names are reported and ignored.
pub fn from_args(args: &[String], tool_run: bool) -> CarKind {
    let arg = args
        .iter()
        .position(|a| a == "--car")
        .and_then(|i| args.get(i + 1).cloned());
    if let Some(a) = arg {
        match CarKind::parse(&a) {
            Some(k) => return k,
            None => {
                let keys: Vec<&str> = CarKind::ALL.iter().map(|k| k.key()).collect();
                let (last, rest) = keys.split_last().expect("at least one car");
                eprintln!("7m: --car must be {} or {last}, not '{a}'", rest.join(", "));
            }
        }
    }
    if tool_run {
        return CarKind::default();
    }
    load_saved_from(&file()).unwrap_or_default()
}

/// Whether a car choice made in the game is saved (`car.json`): not in tool runs.
#[derive(bevy::prelude::Resource, Clone, Copy, Debug, Default)]
pub struct CarChoice {
    pub persist: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_parse_and_cycle() {
        for k in CarKind::ALL {
            assert_eq!(CarKind::parse(k.key()), Some(k));
            assert_eq!(CarKind::parse(k.label()), Some(k));
            assert!(!k.label().is_empty());
        }
        assert_eq!(CarKind::parse("Hatchback_4x4"), Some(CarKind::Hatchback4x4));
        assert_eq!(CarKind::parse("tram"), None);
        assert_eq!(CarKind::Roadster.next(), CarKind::Hatchback4x4);
        assert_eq!(CarKind::Hatchback4x4.next(), CarKind::CityCar);
        assert_eq!(CarKind::CityCar.next(), CarKind::CupHatchback);
        // (Round the table, the last back to the first.)
        for w in CarKind::ALL.windows(2) {
            assert_eq!(w[0].next(), w[1]);
        }
        assert_eq!(CarKind::ALL[CarKind::ALL.len() - 1].next(), CarKind::Roadster);
        assert_eq!(CarKind::parse("city-car"), Some(CarKind::CityCar));
        assert_eq!(CarKind::parse("City Car"), Some(CarKind::CityCar));
        assert_eq!(CarKind::default(), CarKind::Roadster);
    }

    /// Every car: each chosen, saved and read back, from the command line too; the city
    /// car's options (who changes gear, its paint) live in the same file and neither
    /// overwrites the other.
    #[test]
    fn every_car_and_the_city_cars_options_round_trip() {
        let dir = std::env::temp_dir().join(format!("m7-car-options-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("car.json");
        assert_eq!(load_options_from(&path), CityOptions::default());
        assert!(CityOptions::default().shift_assist);
        let o = CityOptions {
            shift_assist: false,
            paint: paint_by_name("pastel_blue").unwrap(),
            sunroof_open: true,
        };
        assert!(!CityOptions::default().sunroof_open, "the roof is closed unless opened");
        save_options_to(&path, o).unwrap();
        assert_eq!(load_options_from(&path), o);
        assert!(std::fs::read_to_string(&path).unwrap().contains("\"sunroof\":\"open\""));
        // The roof alone: saved closed and open again, the other options kept.
        for open in [false, true] {
            let o = CityOptions { sunroof_open: open, ..o };
            save_options_to(&path, o).unwrap();
            assert_eq!(load_options_from(&path), o);
        }
        assert_eq!(load_saved_from(&path), None, "no car chosen yet");
        for k in CarKind::ALL {
            save_to(&path, k).unwrap();
            assert_eq!(load_saved_from(&path), Some(k));
            assert_eq!(load_options_from(&path), o, "{k:?}: the options are kept");
            assert!(std::fs::read_to_string(&path).unwrap().ends_with('\n'));
        }
        save_options_to(&path, CityOptions::default()).unwrap();
        assert_eq!(load_saved_from(&path), Some(CarKind::ALL[CarKind::ALL.len() - 1]));
        assert_eq!(load_options_from(&path), CityOptions::default());
        std::fs::write(&path, "{\"car\": \"city-car\", \"city_car_paint\": \"tartan\", \"shift_assist\": 3, \"sunroof\": \"ajar\"}").unwrap();
        assert_eq!(load_options_from(&path), CityOptions::default());
        // A file from before the roof opened: closed.
        std::fs::write(&path, "{\"car\": \"city-car\", \"city_car_paint\": \"ivory\", \"shift_assist\": false}").unwrap();
        let old = load_options_from(&path);
        assert_eq!((old.shift_assist, crate::vehicles::PALETTE[old.paint].0, old.sunroof_open), (false, "ivory", false));
        let _ = std::fs::remove_dir_all(&dir);
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(from_args(&args(&["7m", "--car", "city-car"]), true), CarKind::CityCar);
        let o = options_from_args(&args(&["7m", "--paint", "ivory", "--no-shift-assist"]), true);
        assert_eq!((o.shift_assist, crate::vehicles::PALETTE[o.paint].0), (false, "ivory"));
        assert_eq!(options_from_args(&args(&["7m", "--paint", "tartan"]), true), CityOptions::default());
        assert!(!o.sunroof_open);
        assert!(options_from_args(&args(&["7m", "--sunroof", "open"]), true).sunroof_open);
        assert!(!options_from_args(&args(&["7m", "--sunroof", "closed"]), true).sunroof_open);
        assert_eq!(options_from_args(&args(&["7m", "--sunroof", "ajar"]), true), CityOptions::default());
        assert_eq!(options_from_args(&args(&["7m", "--sunroof"]), true), CityOptions::default());
        assert_eq!(paint_by_name("metallic_grey"), None, "a later car's colour");
        // The city car: one engine, no 4x4 lever, a gearbox without synchromesh.
        let c = CarKind::CityCar;
        assert!(c.crash_box() && !c.engine_swap() && !c.has_transfer());
        assert!(!CarKind::Roadster.crash_box() && !CarKind::Hatchback4x4.crash_box());
        assert!(c.engine("2.0").is_err() && c.engine("0.5").is_ok());
        assert!((c.wheel_turn_deg(&c.params()) / 360.0 - 2.5).abs() < 0.05);
        let mut s = crate::sim::Sim::new();
        s.set_car(c);
        assert!(!s.toggle_transfer() && !s.car.transfer_engaged());
        // The assist is the driver's: it survives a setup change and another car.
        assert!(s.car.params().driveline.crash_box.as_ref().unwrap().assist);
        s.set_shift_assist(false);
        assert!(!s.car.params().driveline.crash_box.as_ref().unwrap().assist);
        s.apply_params(c.params()).unwrap();
        assert!(!s.car.params().driveline.crash_box.as_ref().unwrap().assist);
        s.set_car(CarKind::Roadster);
        s.set_car(c);
        assert!(!s.car.params().driveline.crash_box.as_ref().unwrap().assist);
    }

    /// The sunroof key: the city car's roof opens and closes; on the other cars nothing
    /// happens, whatever the roof's state.
    #[test]
    fn sunroof_key_only_on_the_city_car() {
        let _lock = SUNROOF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for start in [false, true] {
            set_city_sunroof(start);
            for k in CarKind::ALL {
                if k != CarKind::CityCar {
                    assert!(!toggle_sunroof(k), "{k:?}");
                    assert_eq!(city_sunroof_open(), start, "{k:?}");
                }
            }
            assert!(toggle_sunroof(CarKind::CityCar));
            assert_eq!(city_sunroof_open(), !start);
            assert_eq!(city_options_now(&crate::sim::Sim::new()).sunroof_open, !start);
            assert!(toggle_sunroof(CarKind::CityCar));
            assert_eq!(city_sunroof_open(), start);
        }
        set_city_sunroof(false);
        let o = city_options_now(&crate::sim::Sim::new());
        assert_eq!((o.shift_assist, o.paint, o.sunroof_open), (true, city_car_colour(), false));
        assert_eq!((sunroof_by_name("open"), sunroof_by_name(" closed "), sunroof_by_name("Open")), (Some(true), Some(false), None));
    }

    /// The choice survives a restart: written, read back; a missing, broken or unknown
    /// file is no choice.
    #[test]
    fn car_choice_save_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("m7-car-choice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("car.json");
        assert_eq!(load_saved_from(&path), None);
        for k in CarKind::ALL {
            save_to(&path, k).unwrap();
            assert_eq!(load_saved_from(&path), Some(k));
            assert!(std::fs::read_to_string(&path).unwrap().ends_with('\n'));
        }
        std::fs::write(&path, "{\"car\": \"lorry\"}").unwrap();
        assert_eq!(load_saved_from(&path), None);
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(load_saved_from(&path), None);
        let _ = std::fs::remove_dir_all(&dir);
        // `--car` wins for the run; a tool run never reads the saved file.
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(from_args(&args(&["7m", "--car", "hatchback-4x4"]), true), CarKind::Hatchback4x4);
        assert_eq!(from_args(&args(&["7m", "--car", "roadster"]), false), CarKind::Roadster);
        assert_eq!(from_args(&args(&["7m"]), true), CarKind::Roadster);
    }

    /// The dials and gears come from each car's own engine and gearbox.
    #[test]
    fn hud_dials_per_car() {
        let r = CarKind::Roadster.dials();
        assert_eq!((r.tacho_max, r.redline, r.speedo_max, r.gears), (8000.0, 7300.0, 240.0, 5));
        let h = CarKind::Hatchback4x4.dials();
        assert_eq!((h.tacho_max, h.redline, h.speedo_max, h.gears), (7000.0, 5700.0, 160.0, 5));
        // The city car: four gears, a rev dial to 6000 for an engine out of breath at 5000.
        let c = CarKind::CityCar.dials();
        assert_eq!((c.tacho_max, c.redline, c.speedo_max, c.gears), (6000.0, 4700.0, 120.0, 4));
        assert_eq!(CarKind::CityCar.params().engine.limiter_rpm, 5000.0);
        for k in CarKind::ALL {
            let d = k.dials();
            let lim = k.params().engine.limiter_rpm as f32;
            assert!(d.redline < lim && lim < d.tacho_max, "{k:?}");
            assert_eq!((d.speedo_max / d.speedo_major).fract(), 0.0);
        }
    }

    /// The saloon: its dials from its engine's limiter (6000 rpm: a dial to 7000, red from
    /// 5700), four gears and a speedometer to 200 for a top speed of about 176 km/h; one
    /// engine, no lever, a synchromesh gearbox; its steering wheel 4 turns lock to lock;
    /// its engine's voice from six cylinders firing evenly; the traction aid on the rear
    /// wheels; the camera's eye in its cabin, on the left.
    #[test]
    fn saloon_dials_and_fittings() {
        let k = CarKind::Saloon;
        assert_eq!((k.key(), k.label()), ("saloon", "saloon"));
        assert_eq!(CarKind::parse("saloon"), Some(k));
        let d = k.dials();
        assert_eq!((d.tacho_max, d.redline, d.speedo_max, d.speedo_major, d.gears), (7000.0, 5700.0, 200.0, 20.0, 4));
        let p = k.params();
        assert_eq!(p.engine.limiter_rpm, 6000.0);
        assert!(!k.crash_box() && !k.engine_swap() && !k.has_transfer());
        assert!(k.engine("2.3v6").is_ok() && k.engine("2.0").is_err());
        assert!((k.wheel_turn_deg(&p) / 360.0 - 4.0).abs() < 0.05);
        assert_eq!((p.engine.cylinders, p.engine.firing_deg.len()), (6, 6));
        assert!(p.engine.firing_deg.windows(2).all(|w| (w[1] - w[0] - 120.0).abs() < 1e-9), "{:?}", p.engine.firing_deg);
        assert!(matches!(k.def().traction_axle, Axle::Rear));
        assert!(k.camera().eye[2] < 0.0, "left-hand drive");
        // Its contact outline: the wheels inside the body's box, the box as long as the
        // drawn body (4.27 m; the physics' published length is 4.34 m).
        let sh = (k.def().shape)(&p);
        let body = sh.pieces[0];
        assert!((body.1 - body.0 - 4.27).abs() < 0.005, "{body:?}");
        assert!(((body.3 - body.2) as f64 - m7_physics::cars::saloon::WIDTH).abs() < 1e-6);
        assert!((m7_physics::cars::saloon::LENGTH - (body.1 - body.0) as f64 - 0.07).abs() < 0.005);
        for w in &sh.pieces[1..] {
            assert!(w.0 > body.0 && w.1 < body.1 && w.2 > body.2 && w.3 < body.3, "{w:?}");
        }
        assert!(k.def().builtin_setups.is_empty());
        assert_eq!(k.setups_subdir(), Some("saloon"));
    }

    /// The bus: the HUD's dials from its engine's limiter (4600 rpm: a dial to 5000, red
    /// from 4300; its cabin has a speedometer alone) and a speedometer to 120 for a top
    /// speed of about 113 km/h, four gears; one engine, no lever, a synchromesh gearbox;
    /// its steering wheel 2.8 turns lock to lock; its engine's voice from four cylinders
    /// firing evenly; the traction aid on the rear wheels; the camera's eye in its cabin,
    /// on the left, over the front axle; its setups in their own folder; its paint one of
    /// the six period colours, saved under its own key, `--paint` its own when it is the
    /// car driven.
    #[test]
    fn bus_dials_and_fittings() {
        use crate::vehicles::{CLASSIC_COLOURS, PALETTE};
        let k = CarKind::Bus;
        assert_eq!((k.key(), k.label()), ("bus", "bus"));
        assert_eq!(CarKind::parse("bus"), Some(k));
        assert_eq!(CarKind::ALL.last(), Some(&k));
        let d = k.dials();
        assert_eq!(
            (
                d.tacho_max,
                d.redline,
                d.speedo_max,
                d.speedo_major,
                d.gears
            ),
            (5000.0, 4300.0, 120.0, 20.0, 4)
        );
        let p = k.params();
        assert_eq!(p.engine.limiter_rpm, 4600.0);
        assert!(!k.crash_box() && !k.engine_swap() && !k.has_transfer());
        assert!(k.engine("1.5").is_ok() && k.engine("2.0").is_err());
        assert!((k.wheel_turn_deg(&p) / 360.0 - 2.8).abs() < 0.05);
        assert_eq!((p.engine.cylinders, p.engine.firing_deg.len()), (4, 4));
        assert!(
            p.engine
                .firing_deg
                .windows(2)
                .all(|w| (w[1] - w[0] - 180.0).abs() < 1e-9),
            "{:?}",
            p.engine.firing_deg
        );
        assert!(matches!(k.def().traction_axle, Axle::Rear));
        let cam = k.camera();
        assert!(cam.eye[2] < 0.0, "left-hand drive");
        assert!(
            cam.eye[0] > 0.9 && cam.eye[0] < 0.5 * p.wheelbase as f32,
            "over the front axle: {:?}",
            cam.eye
        );
        // (Further back and higher than any other car's chase camera: a tall box.)
        for other in CarKind::ALL {
            let c = other.camera();
            assert!(
                other == k || (c.chase_back < cam.chase_back && c.chase_up < cam.chase_up),
                "{other:?}"
            );
        }
        assert!(k.def().builtin_setups.is_empty());
        assert_eq!(k.setups_subdir(), Some("bus"));
        // Its paint.
        let i = options::find(k, options::Role::Paint).unwrap();
        assert_eq!(k.def().options.len(), 1);
        let def = options::defaults(k)[i];
        assert_eq!(PALETTE[def].0, "sea_blue");
        let dir = std::env::temp_dir().join(format!("m7-bus-options-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("car.json");
        assert_eq!(options::load_from(&path, k), options::defaults(k));
        for (n, (name, _)) in PALETTE[..CLASSIC_COLOURS].iter().enumerate() {
            options::save_to(&path, k, &[n]).unwrap();
            assert_eq!(options::load_from(&path, k), vec![n], "{name}");
            assert!(std::fs::read_to_string(&path)
                .unwrap()
                .contains(&format!("\"bus_paint\":\"{name}\"")));
        }
        // (A colour that is not one of its six: the default.)
        std::fs::write(&path, "{\"car\": \"bus\", \"bus_paint\": \"bronze\"}").unwrap();
        assert_eq!(options::load_from(&path, k), options::defaults(k));
        assert_eq!(load_saved_from(&path), Some(k));
        let _ = std::fs::remove_dir_all(&dir);
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let a = args(&["7m", "--car", "bus", "--paint", "pastel-blue"]);
        assert_eq!(from_args(&a, true), k);
        assert_eq!(
            PALETTE[options::from_args(&a, true, k, k)[i]].0,
            "pastel_blue"
        );
        assert!(options::check_args(&a[1..], k).is_ok());
        assert!(
            options::check_args(&args(&["--paint", "bronze"]), k).is_err(),
            "bronze is not one of its six"
        );
        // (Driving another car, `--paint` is not the bus's.)
        let a = args(&["7m", "--paint", "mint"]);
        assert_eq!(
            options::from_args(&a, true, k, CarKind::Roadster),
            options::defaults(k)
        );
        assert_eq!(k.paint(), options::stored(k, i));
    }

    /// The saloon's paint: any palette colour, saved under its own key beside the city
    /// car's and read back; `--paint` is the saloon's when the saloon is driven and the
    /// city car's otherwise; the odd colours come with the vinyl roof, as parked.
    #[test]
    fn saloon_paint_round_trip_and_flag() {
        use crate::vehicles::{vinyl_roof, VehicleKind, PALETTE};
        let k = CarKind::Saloon;
        let i = options::find(k, options::Role::Paint).unwrap();
        assert_eq!(k.def().options.len(), 1);
        let def = options::defaults(k)[i];
        assert_eq!(PALETTE[def].0, "mustard");
        assert!(!vinyl_roof(VehicleKind::Saloon, def) && vinyl_roof(VehicleKind::Saloon, def + 1));
        let dir = std::env::temp_dir().join(format!("m7-saloon-options-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("car.json");
        assert_eq!(options::load_from(&path, k), options::defaults(k));
        let city = CityOptions {
            shift_assist: false,
            paint: paint_by_name("ivory").unwrap(),
            sunroof_open: false,
        };
        save_options_to(&path, city).unwrap();
        for (n, (name, _)) in PALETTE.iter().enumerate() {
            options::save_to(&path, k, &[n]).unwrap();
            assert_eq!(options::load_from(&path, k), vec![n], "{name}");
            assert!(std::fs::read_to_string(&path).unwrap().contains(&format!("\"saloon_paint\":\"{name}\"")));
        }
        assert_eq!(load_options_from(&path), city, "the city car's options are kept");
        std::fs::write(&path, "{\"car\": \"saloon\", \"saloon_paint\": \"tartan\"}").unwrap();
        assert_eq!(options::load_from(&path, k), options::defaults(k));
        assert_eq!(load_saved_from(&path), Some(k));
        let _ = std::fs::remove_dir_all(&dir);
        // The flag.
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let a = args(&["7m", "--car", "saloon", "--paint", "dark-green"]);
        assert_eq!(from_args(&a, true), k);
        assert_eq!(PALETTE[options::from_args(&a, true, k, k)[i]].0, "dark_green");
        assert_eq!(options_from_args(&a, true), CityOptions::default(), "not the city car's this run");
        // (Driving another car, `--paint` is the city car's, as it was.)
        let a = args(&["7m", "--paint", "ivory"]);
        assert_eq!(options::from_args(&a, true, k, CarKind::Roadster), options::defaults(k));
        assert_eq!(PALETTE[options_from_args(&a, true).paint].0, "ivory");
        // An unknown colour: the default.
        let a = args(&["7m", "--car", "saloon", "--paint", "tartan"]);
        assert_eq!(options::from_args(&a, true, k, k), options::defaults(k));
        // The drawn car wears the stored choice.
        assert_eq!(k.paint(), options::stored(k, i));
    }

    /// The 4x4 lever: nothing on the roadster (no transfer), in and out on the hatchback.
    #[test]
    fn lever_ignored_on_roadster() {
        let mut s = crate::sim::Sim::new();
        let before = format!("{:?}", s.car.params());
        assert!(!s.toggle_transfer());
        assert!(!s.toggle_transfer());
        assert!(!s.car.transfer_engaged());
        assert_eq!(format!("{:?}", s.car.params()), before);
        s.set_car(CarKind::Hatchback4x4);
        assert!(!s.car.transfer_engaged());
        assert!(s.toggle_transfer());
        assert!(s.car.transfer_engaged());
        assert!(!s.toggle_transfer());
        // A new car comes with its lever out.
        s.toggle_transfer();
        s.set_car(CarKind::Roadster);
        s.set_car(CarKind::Hatchback4x4);
        assert!(!s.car.transfer_engaged());
    }

    /// The car's own control (one key, one button): the city car's roof, the hatchback
    /// 4x4's lever; the other cars have none, and no button for it.
    #[test]
    fn own_control_by_car() {
        for k in [CarKind::CityCar, CarKind::Hatchback4x4] {
            assert!(has_own_control(k), "{k:?}");
        }
        for k in [
            CarKind::Roadster,
            CarKind::CupHatchback,
            CarKind::Saloon,
            CarKind::Bus,
        ] {
            assert!(!has_own_control(k), "{k:?}");
            assert_eq!(own_control_label(k), None, "{k:?}");
        }
        assert_eq!(own_control_label(CarKind::CityCar), Some("ROOF"));
        assert_eq!(own_control_label(CarKind::Hatchback4x4), Some("4x4"));
        // Every car of the table: the label exactly where there is a control.
        for k in CarKind::ALL {
            assert_eq!(own_control_label(k).is_some(), has_own_control(k), "{k:?}");
        }
    }

    #[test]
    fn engines_and_steering_per_car() {
        assert!(CarKind::Roadster.engine_swap());
        assert!(!CarKind::Hatchback4x4.engine_swap());
        for k in CarKind::ALL {
            // The default engine is the first listed.
            assert_eq!(k.params().engine.id, k.engines()[0].0);
            for (code, _) in k.engines() {
                assert_eq!(k.engine(code).unwrap().id, *code);
            }
        }
        assert!(CarKind::Hatchback4x4.engine("2.0").is_err());
        assert!(CarKind::Roadster.engine("0.97").is_err());
        let turns = |k: CarKind| k.wheel_turn_deg(&k.params()) / 360.0;
        assert_eq!(turns(CarKind::Roadster), crate::shaping::WHEEL_TURN / 360.0);
        assert!((turns(CarKind::Hatchback4x4) - 3.5).abs() < 1e-9);
        assert!(CarKind::Hatchback4x4.has_transfer() && !CarKind::Roadster.has_transfer());
    }

    /// The fourth car: the O key goes round all four and back; the cup hatchback's options
    /// (tyres, engine, livery) are saved beside the car and the city car's without
    /// disturbing either, bad values fall back to the defaults, and `--livery`, `--tyres`,
    /// `--engine` override them for one run (tool runs ignore the saved ones). Its dials
    /// come from its engine's limits; the options act only on it.
    #[test]
    fn every_car_and_the_cup_hatchbacks_options_round_trip() {
        let mut k = CarKind::Roadster;
        for _ in 0..CarKind::ALL.len() {
            k = k.next();
        }
        assert_eq!(k, CarKind::Roadster);
        assert_eq!(CarKind::parse("cup-hatchback"), Some(CarKind::CupHatchback));
        let d = CarKind::CupHatchback.dials();
        assert_eq!((d.tacho_max, d.redline, d.speedo_max, d.gears), (8000.0, 6900.0, 240.0, 5));
        assert!(CarKind::CupHatchback.engine_swap());

        let dir = std::env::temp_dir().join(format!("m7-cup-options-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("car.json");
        assert_eq!(load_cup_options_from(&path), CupOptions::default());
        let city = CityOptions { shift_assist: false, paint: 3, sunroof_open: true };
        save_options_to(&path, city).unwrap();
        let o = CupOptions {
            tyres: m7_physics::cars::cup_hatchback::TyreSet::Road,
            engine: "1.6f",
            livery: livery_by_name("sea-blue").unwrap(),
        };
        save_cup_options_to(&path, o).unwrap();
        save_to(&path, CarKind::CupHatchback).unwrap();
        assert_eq!(load_cup_options_from(&path), o);
        assert_eq!(load_options_from(&path), city, "the city car's options are kept");
        assert_eq!(load_saved_from(&path), Some(CarKind::CupHatchback));
        std::fs::write(&path, "{\"car\": \"cup-hatchback\", \"cup_tyres\": \"wet\", \"cup_engine\": \"2.0\", \"cup_livery\": \"tartan\"}").unwrap();
        assert_eq!(load_cup_options_from(&path), CupOptions::default());
        let _ = std::fs::remove_dir_all(&dir);

        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let o = cup_options_from_args(&args(&["7m", "--livery", "1", "--tyres", "road", "--engine", "1.6f"]), true, CarKind::CupHatchback);
        assert_eq!((o.livery, o.tyres, o.engine), (1, m7_physics::cars::cup_hatchback::TyreSet::Road, "1.6f"));
        assert_eq!(cup_options_from_args(&args(&["7m", "--tyres", "bald"]), true, CarKind::CupHatchback), CupOptions::default());

        // The sim fits them when the car is chosen, and only to it.
        let tyres = |s: &crate::sim::Sim| crate::tuning::tyres_of(CarKind::CupHatchback, s.car.params()).map(|t| t.key());
        let mut s = crate::sim::Sim::new();
        let row = |r| options::find(CarKind::CupHatchback, r).unwrap();
        let mut v = options::defaults(CarKind::CupHatchback);
        (v[row(options::Role::Tyres)], v[row(options::Role::Engine)]) = (1, 1);
        options::put_held(CarKind::CupHatchback, &mut s, &v);
        assert_eq!(s.car.params().engine.id, CarKind::Roadster.params().engine.id);
        s.set_car(CarKind::CupHatchback);
        assert_eq!(s.car.params().engine.id, "1.6f");
        assert_eq!(tyres(&s), Some("road"));
        options::choose(&mut s, row(options::Role::Tyres), 0).unwrap();
        assert_eq!(tyres(&s), Some("slick"));
        s.set_car(CarKind::CityCar);
        // (The city car as it comes, on its own tyres, rims and engine, none of the cup
        // hatchback's.)
        assert_eq!(format!("{:?}", s.car.params()), format!("{:?}", CarKind::CityCar.params()));
        assert_eq!(s.car.params().engine.id, "0.5");
    }
}
