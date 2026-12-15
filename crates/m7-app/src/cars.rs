//! The cars a player can drive, and what the app needs to know about each beyond its
//! physics (`m7_physics::cars`): its name, contact outline, camera positions, dials, engine
//! note, steering-wheel turns, the engines it can take, its setups and how it is drawn.
//!
//! The choice is saved in `car.json` next to `graphics.json` (see `paths`) when made in the
//! game (drawer row or the car key); `--car` (and the web page's `?car=`) applies to one
//! run only, as `--quality` does. Tool runs (`--screenshot`, `--bench`, `--selftest`)
//! never read or write it.

use crate::contact::{CarShape, HATCH_4X4_SHAPE, ROADSTER_SHAPE};
use crate::vehicles::VehicleKind;
use m7_physics::engine::EngineParams;
use m7_physics::CarParams;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CarKind {
    /// The open-wheel roadster (spaceframe, de Dion rear, rear drive).
    #[default]
    Roadster,
    /// The small 1980s hatchback with part-time four-wheel drive (unibody, struts in
    /// front, a leaf-sprung rigid axle behind, front drive with a lever for the rear).
    Hatchback4x4,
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

/// The synthesised engine note (`audio`): weights of the 2nd, 4th and 6th crank orders
/// (the firing frequency and its harmonics of a four-cylinder) and of the half order (the
/// lumpy burble), the hardening with load, the intake hiss and the overall volume.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineVoice {
    pub orders: [f32; 4],
    pub edge: f32,
    pub hiss: f32,
    pub volume: f32,
}

impl CarKind {
    pub const ALL: [CarKind; 2] = [CarKind::Roadster, CarKind::Hatchback4x4];

    /// The name in `car.json`, `--car` and the control channel.
    pub fn key(self) -> &'static str {
        match self {
            CarKind::Roadster => "roadster",
            CarKind::Hatchback4x4 => "hatchback-4x4",
        }
    }

    /// The name shown to the player.
    pub fn label(self) -> &'static str {
        match self {
            CarKind::Roadster => "roadster",
            CarKind::Hatchback4x4 => "hatchback 4x4",
        }
    }

    /// `roadster`, `hatchback-4x4` (also with `_` or a space).
    pub fn parse(s: &str) -> Option<CarKind> {
        let s = s.trim().to_lowercase().replace(['_', ' '], "-");
        CarKind::ALL.into_iter().find(|k| k.key() == s)
    }

    /// The next car (the car key cycles through them).
    pub fn next(self) -> CarKind {
        let i = CarKind::ALL.iter().position(|k| *k == self).unwrap_or(0);
        CarKind::ALL[(i + 1) % CarKind::ALL.len()]
    }

    /// The car's default setup.
    pub fn params(self) -> CarParams {
        match self {
            CarKind::Roadster => CarParams::roadster(),
            CarKind::Hatchback4x4 => CarParams::hatchback_4x4(),
        }
    }

    /// The engines the car can take: (code, label). The first is its default; a car with
    /// one engine has no engine swap.
    pub fn engines(self) -> &'static [(&'static str, &'static str)] {
        match self {
            CarKind::Roadster => &[("2.0", "2.0 l / 180 bhp"), ("1.6", "1.6 l / 135 bhp")],
            CarKind::Hatchback4x4 => &[("0.97", "965 cc / 48 CV")],
        }
    }

    /// Whether the engine key and the drawer's engine row do anything.
    pub fn engine_swap(self) -> bool {
        self.engines().len() > 1
    }

    /// One of the car's engines by code.
    pub fn engine(self, code: &str) -> Result<EngineParams, String> {
        match (self, code) {
            (CarKind::Roadster, "2.0") => Ok(EngineParams::i4_2000()),
            (CarKind::Roadster, "1.6") => Ok(EngineParams::i4_1600()),
            (CarKind::Roadster, _) => Err(format!(
                "unknown engine '{code}': use \"2.0\" (2.0 l / 180 bhp) or \"1.6\" (1.6 l / 135 bhp)"
            )),
            (CarKind::Hatchback4x4, "0.97") => Ok(m7_physics::cars::hatchback_4x4::engine()),
            (CarKind::Hatchback4x4, _) => Err(format!(
                "the hatchback 4x4 has one engine (\"0.97\", 965 cc / 48 CV), not '{code}'"
            )),
        }
    }

    /// The contact outline (`contact`).
    pub fn shape(self) -> &'static CarShape {
        match self {
            CarKind::Roadster => &ROADSTER_SHAPE,
            CarKind::Hatchback4x4 => &HATCH_4X4_SHAPE,
        }
    }

    pub fn camera(self) -> CarCamera {
        match self {
            // Driver's eyes in the right-hand seat, inside the helmet.
            CarKind::Roadster => CarCamera {
                chase_back: 6.0,
                chase_up: 2.1,
                chase_look: 0.7,
                chase_ahead: 2.0,
                eye: [-0.27, 0.97, 0.24],
            },
            // A taller car: the chase camera a little further back and higher. The driver
            // sits on the left (left-hand drive), eyes about 1.17 m off the ground under
            // the 1.46 m roof, 0.5 m behind the windscreen's top and 0.6 m behind the
            // steering wheel (`car_view`).
            CarKind::Hatchback4x4 => CarCamera {
                chase_back: 6.6,
                chase_up: 2.4,
                chase_look: 0.9,
                chase_ahead: 2.0,
                eye: [-0.28, 1.17, -0.33],
            },
        }
    }

    /// The dials, from the car's default engine and gearbox: the rev counter's full scale
    /// is the limiter plus 400 rpm rounded up to a thousand, its red line 300 rpm under the
    /// limiter (the roadster: 8000 and 7300 as on its dash, for either engine).
    pub fn dials(self) -> Dials {
        let p = self.params();
        let lim = p.engine.limiter_rpm as f32;
        let (speedo_max, speedo_major) = match self {
            CarKind::Roadster => (240.0, 40.0),
            // Top speed about 135 km/h.
            CarKind::Hatchback4x4 => (160.0, 20.0),
        };
        Dials {
            tacho_max: ((lim + 400.0) / 1000.0).ceil() * 1000.0,
            redline: lim - 300.0,
            speedo_max,
            speedo_major,
            gears: p.driveline.ratios.len() as i32,
        }
    }

    pub fn voice(self) -> EngineVoice {
        match self {
            // The 2.0 l twin-cam on open exhausts: deep, burbling, hard-edged on load.
            CarKind::Roadster => EngineVoice {
                orders: [0.55, 0.30, 0.18, 0.15],
                edge: 3.0,
                hiss: 0.25,
                volume: 0.18,
            },
            // A small pushrod four on a silenced exhaust: thinner and buzzier (more of the
            // higher orders), hardly any burble, softer on load, quieter.
            CarKind::Hatchback4x4 => EngineVoice {
                orders: [0.50, 0.40, 0.24, 0.05],
                edge: 1.6,
                hiss: 0.14,
                volume: 0.15,
            },
        }
    }

    /// Steering-wheel rotation lock to lock [deg]: the roadster keeps the input shaping's
    /// own figure (`shaping::WHEEL_TURN`); the others from their steering gear (rack travel
    /// each way over rack per radian of steering wheel), about 3.5 turns on the hatchback.
    pub fn wheel_turn_deg(self, p: &CarParams) -> f64 {
        match self {
            CarKind::Roadster => crate::shaping::WHEEL_TURN,
            _ => (2.0 * p.steering.rack_travel / p.steering.rack_per_rad.abs()).to_degrees(),
        }
    }

    /// The car's own folder in the setups folder (the roadster's setups are the folder
    /// itself, as before there was a second car).
    pub fn setups_subdir(self) -> Option<&'static str> {
        match self {
            CarKind::Roadster => None,
            CarKind::Hatchback4x4 => Some("hatchback-4x4"),
        }
    }

    /// The vehicle prop it is drawn from (`vehicles`), and in which palette colour; None:
    /// its own model (`car_view`).
    pub fn prop(self) -> Option<(VehicleKind, usize)> {
        match self {
            CarKind::Roadster => None,
            // Red.
            CarKind::Hatchback4x4 => Some((VehicleKind::Hatchback4x4, 2)),
        }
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

pub fn save_to(path: &std::path::Path, kind: CarKind) -> Result<(), String> {
    if let Some(d) = path.parent() {
        let _ = crate::store::create_dir_all(d);
    }
    crate::store::write(path, &to_json(kind)).map_err(|e| format!("cannot save {}: {e}", path.display()))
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
            None => eprintln!("7m: --car must be roadster or hatchback-4x4, not '{a}'"),
        }
    }
    if tool_run {
        return CarKind::Roadster;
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
        assert_eq!(CarKind::parse("bus"), None);
        assert_eq!(CarKind::Roadster.next(), CarKind::Hatchback4x4);
        assert_eq!(CarKind::Hatchback4x4.next(), CarKind::Roadster);
        assert_eq!(CarKind::default(), CarKind::Roadster);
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
        for k in CarKind::ALL {
            let d = k.dials();
            let lim = k.params().engine.limiter_rpm as f32;
            assert!(d.redline < lim && lim < d.tacho_max, "{k:?}");
            assert_eq!((d.speedo_max / d.speedo_major).fract(), 0.0);
        }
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
}
