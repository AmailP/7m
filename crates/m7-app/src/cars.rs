//! The cars a player can drive, and what the app needs to know about each beyond its
//! physics (`m7_physics::cars`): its name, contact outline, camera positions, dials, engine
//! note, steering-wheel turns, the engines it can take, its setups and how it is drawn.
//!
//! The choice is saved in `car.json` next to `graphics.json` (see `paths`) when made in the
//! game (drawer row or the car key); `--car` (and the web page's `?car=`) applies to one
//! run only, as `--quality` does. Tool runs (`--screenshot`, `--bench`, `--selftest`)
//! never read or write it.

use crate::contact::{cup_hatch_shape, CarShape, CITY_CAR_SHAPE, HATCH_4X4_SHAPE, ROADSTER_SHAPE};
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
    /// The small rear-engined city car of the 1960s (unibody, a transverse leaf in front,
    /// semi-trailing arms behind, an air-cooled twin and a four-speed gearbox without
    /// synchromesh).
    CityCar,
    /// The five-door front-drive supermini of about 2000 prepared for club circuit racing
    /// (unibody with a roll cage, struts in front, a twist-beam rear axle, an open
    /// differential, slicks).
    CupHatchback,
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

impl CarKind {
    pub const ALL: [CarKind; 4] = [
        CarKind::Roadster,
        CarKind::Hatchback4x4,
        CarKind::CityCar,
        CarKind::CupHatchback,
    ];

    /// The name in `car.json`, `--car` and the control channel.
    pub fn key(self) -> &'static str {
        match self {
            CarKind::Roadster => "roadster",
            CarKind::Hatchback4x4 => "hatchback-4x4",
            CarKind::CityCar => "city-car",
            CarKind::CupHatchback => "cup-hatchback",
        }
    }

    /// The name shown to the player.
    pub fn label(self) -> &'static str {
        match self {
            CarKind::Roadster => "roadster",
            CarKind::Hatchback4x4 => "hatchback 4x4",
            CarKind::CityCar => "city car",
            CarKind::CupHatchback => "cup hatchback",
        }
    }

    /// `roadster`, `hatchback-4x4`, `city-car`, `cup-hatchback` (also with `_` or a space).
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
            CarKind::CityCar => CarParams::city_car(),
            CarKind::CupHatchback => CarParams::cup_hatchback(),
        }
    }

    /// The engines the car can take: (code, label). The first is its default; a car with
    /// one engine has no engine swap.
    pub fn engines(self) -> &'static [(&'static str, &'static str)] {
        match self {
            CarKind::Roadster => &[("2.0", "2.0 l / 180 bhp"), ("1.6", "1.6 l / 135 bhp")],
            CarKind::Hatchback4x4 => &[("0.97", "965 cc / 48 CV")],
            CarKind::CityCar => &[("0.5", "499.5 cc twin / 18 CV")],
            CarKind::CupHatchback => &[("1.6c", "1.6 cup / 130 bhp"), ("1.6f", "1.6 free intake / 168 bhp")],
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
            (CarKind::CityCar, "0.5") => Ok(m7_physics::cars::city_car::engine()),
            (CarKind::CityCar, _) => Err(format!(
                "the city car has one engine (\"0.5\", 499.5 cc twin / 18 CV), not '{code}'"
            )),
            (CarKind::CupHatchback, "1.6c") => Ok(m7_physics::cars::cup_hatchback::cup_engine()),
            (CarKind::CupHatchback, "1.6f") => Ok(m7_physics::cars::cup_hatchback::cup_engine_free_intake()),
            (CarKind::CupHatchback, _) => Err(format!(
                "unknown engine '{code}': use \"1.6c\" (cup, 130 bhp) or \"1.6f\" (free intake, 168 bhp)"
            )),
        }
    }

    /// The contact outline (`contact`).
    pub fn shape(self) -> &'static CarShape {
        match self {
            CarKind::Roadster => &ROADSTER_SHAPE,
            CarKind::Hatchback4x4 => &HATCH_4X4_SHAPE,
            CarKind::CityCar => &CITY_CAR_SHAPE,
            // (On its default slicks; `Sim` asks for the set fitted.)
            CarKind::CupHatchback => cup_hatch_shape(crate::tuning::CupTyres::Slick),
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
            // A very small car: the chase camera closer and lower. The driver sits on the
            // left, low and close to the screen: the eyes about 1.11 m off the ground
            // under the 1.32 m roof, 0.44 m behind the screen's top edge and 0.67 m behind
            // its base (`car_view::city`; the model's frame is 0.065 m ahead of the
            // chassis frame and 0.015 m above it).
            CarKind::CityCar => CarCamera {
                chase_back: 5.2,
                chase_up: 1.9,
                chase_look: 0.7,
                chase_ahead: 2.0,
                eye: crate::car_view::CITY_EYE,
            },
            // A low car: the chase camera a little lower than the hatchback's. The driver
            // sits on the left in a race seat, low and back: the eyes about 1.05 m off the
            // ground under the 1.34 m roof (helmet clear of the cage's roof bars), about
            // 0.5 m behind the steering wheel's centre (`cup_cabin`).
            CarKind::CupHatchback => CarCamera {
                chase_back: 6.3,
                chase_up: 2.1,
                chase_look: 0.8,
                chase_ahead: 2.0,
                eye: crate::cup_cabin::eye(),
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
            // Top speed about 95 km/h; the car's own speedometer reads to 120.
            CarKind::CityCar => (120.0, 20.0),
            // Top speed about 213 km/h on the cup engine (power-limited; fifth reaches
            // about 226 at the limiter).
            CarKind::CupHatchback => (240.0, 40.0),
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
                pulse: 0.0,
            },
            // A small pushrod four on a silenced exhaust: thinner and buzzier (more of the
            // higher orders), hardly any burble, softer on load, quieter.
            CarKind::Hatchback4x4 => EngineVoice {
                orders: [0.50, 0.40, 0.24, 0.05],
                edge: 1.6,
                hiss: 0.14,
                volume: 0.15,
                pulse: 0.0,
            },
            // The air-cooled twin, both pistons rising together: one firing each crank
            // revolution, so the note sits an octave under a four's at the same speed, each
            // beat heard on its own at low speed (the pulses), with the fan's and the
            // valve gear's clatter over it (more hiss), soft on load.
            CarKind::CityCar => EngineVoice {
                // (Firing evenly: nothing at half the firing frequency.)
                orders: [0.62, 0.34, 0.20, 0.0],
                edge: 2.2,
                hiss: 0.30,
                volume: 0.17,
                pulse: 0.55,
            },
            // The race four on a free tubular exhaust: the roadster's open-pipe hardness and
            // more (a rasp on load), louder, more induction noise through the single
            // throttle; firing evenly (no half order).
            CarKind::CupHatchback => EngineVoice {
                orders: [0.55, 0.36, 0.24, 0.0],
                edge: 3.6,
                hiss: 0.30,
                volume: 0.21,
                pulse: 0.0,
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
            CarKind::CityCar => Some("city-car"),
            CarKind::CupHatchback => Some("cup-hatchback"),
        }
    }

    /// The vehicle prop it is drawn from (`vehicles`), and in which palette colour; None:
    /// its own model (`car_view`).
    pub fn prop(self) -> Option<(VehicleKind, usize)> {
        match self {
            CarKind::Roadster => None,
            // Red.
            CarKind::Hatchback4x4 => Some((VehicleKind::Hatchback4x4, 2)),
            // Red too (`CITY_CAR_COLOUR`; `M7_CAR_COLOUR` paints a screenshot run's car
            // another palette colour).
            CarKind::CityCar => Some((VehicleKind::CityCar, city_car_colour())),
            // Its livery by palette index (`vehicles::cup_livery`; `cup_livery`).
            CarKind::CupHatchback => Some((VehicleKind::CupHatchback, cup_livery())),
        }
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

/// Save the car chosen; the file's other entries (the options below) are kept.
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
        CityOptions {
            shift_assist: true,
            paint: CITY_CAR_COLOUR,
            sunroof_open: false,
        }
    }
}

/// The city car's paint unless another is chosen: red.
pub const CITY_CAR_COLOUR: usize = 2;

/// The saved options (the defaults for anything missing or unreadable). A paint outside
/// the city car's period colours (`vehicles::CLASSIC_COLOURS`) is not taken.
pub fn load_options_from(path: &std::path::Path) -> CityOptions {
    let mut o = CityOptions::default();
    let Some(v) = crate::store::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    else {
        return o;
    };
    if let Some(a) = v["shift_assist"].as_bool() {
        o.shift_assist = a;
    }
    if let Some(i) = v["city_car_paint"].as_str().and_then(paint_by_name) {
        o.paint = i;
    }
    if let Some(open) = v["sunroof"].as_str().and_then(sunroof_by_name) {
        o.sunroof_open = open;
    }
    o
}

/// The fabric roof's state by name: `open` or `closed`.
pub fn sunroof_by_name(name: &str) -> Option<bool> {
    match name.trim() {
        "open" => Some(true),
        "closed" => Some(false),
        _ => None,
    }
}

/// One of the city car's period paints by name.
pub fn paint_by_name(name: &str) -> Option<usize> {
    crate::vehicles::PALETTE[..crate::vehicles::CLASSIC_COLOURS]
        .iter()
        .position(|(n, _)| *n == name.trim())
}

pub fn save_options_to(path: &std::path::Path, o: CityOptions) -> Result<(), String> {
    save_entry(path, "shift_assist", serde_json::json!(o.shift_assist))?;
    save_entry(
        path,
        "city_car_paint",
        serde_json::json!(crate::vehicles::PALETTE[o.paint % crate::vehicles::PALETTE.len()].0),
    )?;
    save_entry(
        path,
        "sunroof",
        serde_json::json!(if o.sunroof_open { "open" } else { "closed" }),
    )
}

/// Whether the city car's fabric roof is open, for this run (closed until
/// `set_city_sunroof`): the drawn car follows it (`car_view`), folding the cloth back or
/// drawing it forward.
static CITY_SUNROOF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn city_sunroof_open() -> bool {
    CITY_SUNROOF.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_city_sunroof(open: bool) {
    CITY_SUNROOF.store(open, std::sync::atomic::Ordering::Relaxed);
}

/// Tests that open and close the roof take this first (the state is the run's, not a
/// test's).
#[cfg(test)]
pub static SUNROOF_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Whether a car of `kind` has a roof that opens: the city car's fabric roof (the sunroof
/// key works on it, and the touch layer shows its ROOF button).
pub fn has_sunroof(kind: CarKind) -> bool {
    kind == CarKind::CityCar
}

/// The sunroof key on a car of `kind`: the city car's fabric roof opens or closes (true);
/// the other cars have none and nothing changes (false).
pub fn toggle_sunroof(kind: CarKind) -> bool {
    if !has_sunroof(kind) {
        return false;
    }
    set_city_sunroof(!city_sunroof_open());
    true
}

/// The city car's options as they stand in this run (to save them): `shift_assist` is
/// the sim's, the paint and the roof are the drawn car's.
pub fn city_options_now(shift_assist: bool) -> CityOptions {
    CityOptions {
        shift_assist,
        paint: city_car_colour(),
        sunroof_open: city_sunroof_open(),
    }
}

/// The city car's paint for this run (`CITY_CAR_COLOUR` until `set_city_paint`): the
/// drawn car follows it (`car_view`).
static CITY_PAINT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(CITY_CAR_COLOUR);

pub fn city_car_colour() -> usize {
    CITY_PAINT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_city_paint(colour: usize) {
    CITY_PAINT.store(
        colour % crate::vehicles::CLASSIC_COLOURS,
        std::sync::atomic::Ordering::Relaxed,
    );
}

/// The city car's options for this run: the saved ones (not in tool runs), then
/// `--paint NAME`, `--no-shift-assist` and `--sunroof open|closed` for this run only.
/// Unknown paints and roof states are reported and ignored.
pub fn options_from_args(args: &[String], tool_run: bool) -> CityOptions {
    let mut o = if tool_run {
        CityOptions::default()
    } else {
        load_options_from(&file())
    };
    if let Some(a) = args
        .iter()
        .position(|a| a == "--paint")
        .and_then(|i| args.get(i + 1))
    {
        match paint_by_name(&a.replace('-', "_")) {
            Some(i) => o.paint = i,
            None => eprintln!(
                "7m: --paint must be one of {}, not '{a}'",
                crate::vehicles::PALETTE[..crate::vehicles::CLASSIC_COLOURS]
                    .iter()
                    .map(|(n, _)| n.replace('_', "-"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }
    if args.iter().any(|a| a == "--no-shift-assist") {
        o.shift_assist = false;
    }
    if let Some(a) = args
        .iter()
        .position(|a| a == "--sunroof")
        .and_then(|i| args.get(i + 1))
    {
        match sunroof_by_name(a) {
            Some(open) => o.sunroof_open = open,
            None => eprintln!("7m: --sunroof must be open or closed, not '{a}'"),
        }
    }
    o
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
            None => eprintln!("7m: --car must be roadster, hatchback-4x4, city-car or cup-hatchback, not '{a}'"),
        }
    }
    if tool_run {
        return CarKind::Roadster;
    }
    load_saved_from(&file()).unwrap_or_default()
}

/// The cup hatchback's livery for this run (a `vehicles::PALETTE` index, `CUP_LIVERY`
/// until `set_cup_livery`): the drawn car follows it (`car_view`).
static CUP_LIVERY_NOW: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(CUP_LIVERY);

/// The cup hatchback's livery unless another is chosen: red and white.
pub const CUP_LIVERY: usize = 2;

pub fn cup_livery() -> usize {
    CUP_LIVERY_NOW.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_cup_livery(colour: usize) {
    CUP_LIVERY_NOW.store(
        colour % crate::vehicles::PALETTE.len(),
        std::sync::atomic::Ordering::Relaxed,
    );
}

/// The cup hatchback's options, kept in `car.json` with the car chosen: its tyres, its
/// engine (a `CarKind::engines` code) and its livery (a `vehicles::PALETTE` index).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CupOptions {
    pub tyres: crate::tuning::CupTyres,
    pub engine: &'static str,
    pub livery: usize,
}

impl Default for CupOptions {
    fn default() -> Self {
        CupOptions {
            tyres: crate::tuning::CupTyres::Slick,
            engine: "1.6c",
            livery: CUP_LIVERY,
        }
    }
}

/// One of the cup hatchback's engines by code (`1.6c`, `1.6f`).
pub fn cup_engine_by_code(code: &str) -> Option<&'static str> {
    CarKind::CupHatchback
        .engines()
        .iter()
        .map(|(c, _)| *c)
        .find(|c| *c == code.trim())
}

/// A livery by palette index or name (`vehicles::palette_index`; `-` reads as `_`).
pub fn livery_by_name(name: &str) -> Option<usize> {
    crate::vehicles::palette_index(&name.trim().replace('-', "_"))
}

/// The saved cup hatchback options (the defaults for anything missing or unreadable).
pub fn load_cup_options_from(path: &std::path::Path) -> CupOptions {
    let mut o = CupOptions::default();
    let Some(v) = crate::store::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    else {
        return o;
    };
    if let Some(t) = v["cup_tyres"].as_str().and_then(crate::tuning::cup_tyres_by_key) {
        o.tyres = t;
    }
    if let Some(e) = v["cup_engine"].as_str().and_then(cup_engine_by_code) {
        o.engine = e;
    }
    if let Some(i) = v["cup_livery"]
        .as_str()
        .and_then(|n| crate::vehicles::PALETTE.iter().position(|(p, _)| *p == n))
    {
        o.livery = i;
    }
    o
}

pub fn save_cup_options_to(path: &std::path::Path, o: CupOptions) -> Result<(), String> {
    save_entry(path, "cup_tyres", serde_json::json!(crate::tuning::cup_tyres_key(o.tyres)))?;
    save_entry(path, "cup_engine", serde_json::json!(o.engine))?;
    save_entry(
        path,
        "cup_livery",
        serde_json::json!(crate::vehicles::PALETTE[o.livery % crate::vehicles::PALETTE.len()].0),
    )
}

/// The cup hatchback's options as they stand in this run (to save them): the tyres and
/// engine the sim fits to it, the livery the drawn car's.
pub fn cup_options_now(sim: &crate::sim::Sim) -> CupOptions {
    CupOptions {
        tyres: sim.cup_tyres,
        engine: sim.cup_engine,
        livery: cup_livery(),
    }
}

/// The cup hatchback's options for this run: the saved ones (not in tool runs), then
/// `--livery N|NAME`, `--tyres slick|road` and `--engine 1.6c|1.6f` for this run only.
/// Unknown values are reported (in words that fit `kind`, the car of this run) and
/// ignored.
pub fn cup_options_from_args(args: &[String], tool_run: bool, kind: CarKind) -> CupOptions {
    let mut o = if tool_run {
        CupOptions::default()
    } else {
        load_cup_options_from(&file())
    };
    let arg = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
    };
    let bad = |option: &str, values: &str, a: &str| {
        if kind == CarKind::CupHatchback {
            eprintln!("7m: {option} must be {values}, not '{a}'");
        } else {
            eprintln!(
                "7m: {option} is the cup hatchback's option ({values}), not the {}'s: '{a}' ignored",
                kind.label()
            );
        }
    };
    if let Some(a) = arg("--livery") {
        match livery_by_name(a) {
            Some(i) => o.livery = i,
            None => bad("--livery", "a palette index or colour name: red, sea-blue, ...", a),
        }
    }
    if let Some(a) = arg("--tyres") {
        match crate::tuning::cup_tyres_by_key(a) {
            Some(t) => o.tyres = t,
            None => bad("--tyres", "slick or road", a),
        }
    }
    if let Some(a) = arg("--engine") {
        match cup_engine_by_code(a) {
            Some(e) => o.engine = e,
            None => bad("--engine", "1.6c or 1.6f", a),
        }
    }
    o
}

/// The cup hatchback's parameters with its options' tyres and engine (its default setup
/// otherwise).
pub fn cup_params(tyres: crate::tuning::CupTyres, engine: &str) -> CarParams {
    let mut p = CarKind::CupHatchback.params();
    crate::tuning::fit_cup_tyres(&mut p, tyres);
    if let Ok(e) = CarKind::CupHatchback.engine(engine) {
        p.engine = e;
    }
    p
}

/// Save the cup hatchback's tyres and engine whenever they change in a game run, however
/// they were changed (the engine key, the drawer, the control channel, a setup loaded or
/// reset: `Sim::cup_options_changed`). Tool runs save nothing.
pub fn save_cup_options_on_change(
    mut sim: bevy::prelude::ResMut<crate::SimRes>,
    choice: Option<bevy::prelude::Res<CarChoice>>,
) {
    if !sim.0.cup_options_changed {
        return;
    }
    sim.0.cup_options_changed = false;
    if choice.is_some_and(|c| c.persist) {
        if let Err(e) = save_cup_options_to(&file(), cup_options_now(&sim.0)) {
            bevy::log::warn!("{e}");
        }
    }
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
        assert_eq!(CarKind::Hatchback4x4.next(), CarKind::CityCar);
        assert_eq!(CarKind::CityCar.next(), CarKind::CupHatchback);
        assert_eq!(CarKind::CupHatchback.next(), CarKind::Roadster);
        assert_eq!(CarKind::parse("city-car"), Some(CarKind::CityCar));
        assert_eq!(CarKind::parse("City Car"), Some(CarKind::CityCar));
        assert_eq!(CarKind::default(), CarKind::Roadster);
    }

    /// Every car: each chosen, saved and read back, from the command line too; the city
    /// car's options (who changes gear, its paint) live in the same file and neither
    /// overwrites the other.
    #[test]
    fn every_car_and_the_city_cars_options_round_trip() {
        assert_eq!(CarKind::ALL.len(), 4);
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
        assert_eq!(load_saved_from(&path), Some(CarKind::CupHatchback));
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
            assert_eq!(city_options_now(false).sunroof_open, !start);
            assert!(toggle_sunroof(CarKind::CityCar));
            assert_eq!(city_sunroof_open(), start);
        }
        set_city_sunroof(false);
        let o = city_options_now(true);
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

    /// The fourth car: the O key goes round all four and back; the cup hatchback's options
    /// (tyres, engine, livery) are saved beside the car and the city car's without
    /// disturbing either, bad values fall back to the defaults, and `--livery`, `--tyres`,
    /// `--engine` override them for one run (tool runs ignore the saved ones). Its dials
    /// come from its engine's limits; the options act only on it.
    #[test]
    fn four_cars_and_the_cup_hatchbacks_options_round_trip() {
        let mut k = CarKind::Roadster;
        for _ in 0..4 {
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
            tyres: crate::tuning::CupTyres::Road,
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
        assert_eq!((o.livery, o.tyres, o.engine), (1, crate::tuning::CupTyres::Road, "1.6f"));
        assert_eq!(cup_options_from_args(&args(&["7m", "--tyres", "bald"]), true, CarKind::CupHatchback), CupOptions::default());

        // The sim fits them when the car is chosen, and only to it.
        let mut s = crate::sim::Sim::new();
        s.set_cup_tyres(crate::tuning::CupTyres::Road).unwrap();
        s.set_cup_engine("1.6f").unwrap();
        assert_eq!(s.car.params().engine.id, CarKind::Roadster.params().engine.id);
        s.set_car(CarKind::CupHatchback);
        assert_eq!(s.car.params().engine.id, "1.6f");
        assert_eq!(crate::tuning::cup_tyres(s.car.params()), Some(crate::tuning::CupTyres::Road));
        s.set_cup_tyres(crate::tuning::CupTyres::Slick).unwrap();
        assert_eq!(crate::tuning::cup_tyres(s.car.params()), Some(crate::tuning::CupTyres::Slick));
        s.set_car(CarKind::CityCar);
        assert_eq!(crate::tuning::cup_tyres(s.car.params()), None);
    }
}
