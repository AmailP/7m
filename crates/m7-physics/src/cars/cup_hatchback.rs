//! The cup hatchback: a five-door front-drive supermini of about 2000 (the South American
//! market's version with the 1.6 litre eight-valve single-cam four), prepared for one-make
//! club circuit racing. Steel unibody; transverse engine and five-speed transaxle driving
//! the front wheels through an open differential; MacPherson struts in front, a
//! twist-beam rear axle (two trailing arms joined by a cross beam, separate coil springs
//! and dampers); ventilated front discs, rear drums, power-assisted rack.
//!
//! Two trims are built from the same data (`Trim`): the road car as sold (for checks
//! against road tests) and the race car (the default, `CarParams::cup_hatchback()`).
//!
//! # The base car: measurements and where they come from
//!
//! Source kinds: **database** = a published specification database (period factory
//! figures as listed there; it says itself that it may contain errors); **launch** = a
//! period launch article with the maker's figures and one measured 0-100 time;
//! **guide** = a published gearbox ratio guide covering this gearbox family (not this
//! car's own listing; weak); **forum** = a forum post quoting ratios (weak); **derived** =
//! computed here (formula at the value); **estimate** = from geometry, component masses or
//! physics (basis at the value); **assumed** = no source found, a typical value for the
//! kind of part, flagged.
//!
//! | figure | value | source |
//! |---|---|---|
//! | length, width, height | 3823, 1634, 1397 mm | database |
//! | wheelbase | 2446 mm | database |
//! | track front / rear | 1434 / 1378 mm | database |
//! | kerb mass | 1025 kg (five-door, 1.6); taken with a full 42 l tank | database (the fuel state is assumed) |
//! | weight distribution | from the component masses below | estimate |
//! | engine | 1598 cc, bore × stroke 82.07 × 75.5 mm, 9.5:1, single overhead cam, two valves per cylinder, roller rockers, multipoint injection; 95 cv (69.9 kW) at 5500 rpm, 14.1 kgfm (138 Nm) | database, launch |
//! | peak torque speed | 4250 rpm (the database lists 2250, taken as a misprint: an engine of this kind peaks at 3500-4500) | assumed |
//! | road rev limit | 6300 rpm | assumed |
//! | gearbox | five speeds, transverse two-shaft box | database, launch |
//! | ratios | 3.58, 1.93, 1.28, 0.95, 0.76, reverse 3.62, final 3.82 | guide (the same box behind a 1.6 of the maker's: this car's own listing not found) |
//! | tyres | 175/65 R14 | database |
//! | 0-100 km/h | 10.9 s (maker); 12.7 s (launch article, measured, saloon) | database; launch |
//! | top speed | 178-180 km/h | database; launch |
//! | braking distance | none found | - |
//! | turning circle | 10.3 m | database |
//! | brakes | ventilated front discs, rear drums, servo; sizes: 240 × 20 mm discs, 54 mm caliper piston, 180 mm drums, 17.5 mm wheel cylinders | database (kinds); sizes assumed |
//! | front suspension | MacPherson struts, coil springs, anti-roll bar (18 mm assumed); kingpin inclination 13 deg, scrub radius −5 mm, kingpin offset at the hub 58 mm, caster 2 deg (design point; the model at rest measures −2.7 mm of scrub, the kinematics test prints it) | database (kind); the axis from the layout of front-drive struts of the time (inclination 12-14 deg, scrub −15 to +10 mm, offset 50-65 mm), estimate |
//! | rear suspension | torsion beam, separate coil springs and dampers; rubber bushes 1.5 kN/mm radial | database (kind); layout and bush rate assumed (production twist-beam bushes 1-2 kN/mm) |
//! | steering | power-assisted rack, 3.0 turns lock to lock | database (assistance); turns assumed |
//! | spring rates, dampers | sized for usual ride frequencies (1.3 front / 1.5 Hz rear) | assumed |
//! | body torsional stiffness | about 9000 Nm/deg | assumed (no figure found; usual for a late-1990s steel supermini) |
//! | drag | Cd 0.34 × 1.86 m² | database (the 1.6 of 2000: 0.34; the area listed for the 1995 car of the same body; the measuring basis not stated) |
//! | suspension geometry | from the dimensions above and the layout of the kinds | estimate |
//!
//! # The race preparation: our specification
//!
//! An original specification of our own, in the spirit of the one-make club rules of the
//! period, each item following what club racing commonly does with such a car (one-make
//! club series keep the cars close to production to keep them cheap and equal).
//!
//! * **Mass** (`MASS_ITEMS`, item by item in the test print). Regulation style assumed:
//!   one-make club racing on a production shell, the interior fully stripped; the dash
//!   moulding, the door skins with their glass and winders, all glazing, lights and the
//!   bumper skins kept (no composite panels or plastic glazing). Out go both front seats
//!   and the rear bench, belts, carpets, headlining, door cards, pillar and boot trims,
//!   sound deadening, the spare wheel and jack, the airbag wheel, the power-steering pump
//!   and its plumbing (a manual rack: the base 1.0 car's part), the heater and its blower,
//!   the bumpers' beams and foams, the production battery and exhaust; in go a welded
//!   multi-point roll cage (48 kg: usual for a small five-door), a race seat with its
//!   mounts and a harness, a quick-release wheel, a plumbed-in extinguisher, a battery
//!   cut-off and tow eyes, a light battery and a tubular exhaust. The standard 42 l tank
//!   stays (cups usually keep it), run with 20 l. Driver 80 kg with suit and helmet. What
//!   the items do not find of the published kerb mass (`remainder`: wiring, glass, small
//!   parts) is kept. Result: about 1010 kg with driver (printed by the rest test); not
//!   aimed at any figure.
//! * **Ride height** 40 mm lower on the springs than the road car (shorter springs on
//!   threaded perches), and the smaller wheels take it down another 28 mm; the strut tops
//!   on camber plates.
//! * **Roll-centre correction**: extended lower ball joints, 25 mm (kits give 20-30 mm),
//!   with the kit's tie-rod-end spacer as long, as club racers of this kind fit with the
//!   lowering: the front roll centre at about 115 mm instead of the lowered strut's
//!   (the kinematics test prints both axles').
//! * **Springs**: 60 kN/m front, 70 kN/m rear at the spring (51 / 46 kN/m at the wheel:
//!   motion ratios 0.92 and 0.81): about 2.2 Hz front and 2.7 Hz rear (the suspension
//!   test prints them), the usual 2-2.7 Hz of slick-shod club saloons without aero, the
//!   rear stiffer (front-drive practice: it helps the car turn).
//! * **Dampers**: about 0.3 / 0.6 of critical in bump / rebound at the wheel.
//! * **Anti-roll**: an uprated 22 mm front bar in the production mounts (the uprated bars
//!   made for superminis of the time are 20-24 mm); at the rear a 28 mm solid bar welded
//!   inside the twist beam (club practice 25-30 mm on twist-beam racers; the middle),
//!   twisting with it.
//! * **Alignment**: front camber -3.0 deg from camber plates (the strut top moved inboard,
//!   the strut turning about the lower ball joint by 2.5 deg on the road car's -0.5),
//!   toe-out 0.10 deg per side;
//!   rear camber -1.5 deg, toe-in 0.15 deg (shims at the stub axles).
//! * **Brakes**: production hardware, race pads (mu 0.48) in front, competition linings
//!   in the drums, and an adjustable proportioning valve in the rear line (usual in club
//!   racing: the production car's load-sensing valve is set for road tyres), set by stab
//!   stops (`CUP_REAR_VALVE`): the highest knob step at which no rear wheel locks in
//!   full-pedal stops from 100 and 80 km/h, one step back: 0.35 of the front line
//!   pressure, about 93 % of the brake torque in front. The handbrake works the rear
//!   drums through the shared estimated linkage (`driveline::handbrake_hw`) with a longer
//!   hand lever, 9 to 1 against the production 7 to 1 (`HANDBRAKE_LEVER_RACE`: an
//!   assumed part, chosen at the owner's request, from no car's documents): 1017 Nm per
//!   wheel, 688 Nm on the road car.
//! * **Differential**: open. A plated limited-slip is normal in faster front-drive
//!   classes but one-make club series of this kind usually keep the production open
//!   differential for cost and parity; the inside front wheel's spin out of slow corners
//!   is part of the car's character (checked by a test).
//! * **Final drive**: the production 3.82 (one-make rules usually freeze it): on the 13 in
//!   slick it gives about the overall gearing a 4.25 final gives on a 14 in tyre, the
//!   drag-limited top speed in 5th near the power peak.
//! * **Engine** (`cup_engine`): compression raised to 11.5:1 (skimmed head), a race cam,
//!   ported head, tubular 4-2-1 exhaust, remapped injection; the production single
//!   throttle body and plenum inlet manifold kept (no individual throttles: one-make rules
//!   usually freeze them; this is the stricter of the two honest specifications and the
//!   default); solid valve lash adjusters and stiffer springs for a 7200 rpm limit (mean
//!   piston speed 18.1 m/s). The curve is derived from a volumetric-efficiency model
//!   (see `cup_engine`): about 97 kW (130 bhp) at 6750 rpm and 163 Nm at 5000. Two valves
//!   per cylinder do not limit VE to 1 (tuned runners take it above); the frozen throttle
//!   and plenum do. The freer specification, individual throttles on tuned runners
//!   (`cup_engine_free_intake`), would make about 125 kW (168 bhp) at 7000 rpm.
//! * **Tyres**: a 20.0 × 8.0-13 racing slick (508 mm, 203 mm section) on 13 in alloy
//!   rims of 7-8 in (`TyreSet::Slick`): the club size for small front-drive saloons.
//! * **Rear bushes**: the production rubber bushes kept (1.5 kN/mm radial, assumed): their
//!   compliance steers the axle out of the turn by about 0.03 deg per kN of side force.
//! * **Body**: the cage raises the torsional stiffness by half, to about 13500 Nm/deg
//!   (assumed: published measurements of welded cages in production bodies show 30-100 %).
//!
//! Every coordinate below is in the chassis frame (X forward, Y up, Z right; origin on
//! the ground, mid-wheelbase, centreline); right-hand points are mirrored.

use crate::axle::{Axle, MacPherson, StrutFriction, Suspension, TwistBeam};
use crate::driveline::{BrakeParams, DiffKind, DiffMount, DriveLayout, DrivelineParams, FinalDrive};
use crate::engine::EngineParams;
use crate::fem::Material;
use crate::frame::{FrameDef, FrameParams, TubeKind};
use crate::params::{Aero, Body, BodyContact, CarParams, CoilOver, Rim, Steering};
use crate::tyre::TyreParams;
use nalgebra::Vector3;

/// Wheelbase and tracks [m] (database).
pub const WHEELBASE: f64 = 2.446;
pub const TRACK_FRONT: f64 = 1.434;
pub const TRACK_REAR: f64 = 1.378;
/// Kerb mass with a full tank [kg] (database) and the drivers (road test 75 kg; race 80
/// kg with suit and helmet, assumed).
pub const KERB_MASS: f64 = 1025.0;
pub const ROAD_DRIVER: f64 = 75.0;
pub const RACE_DRIVER: f64 = 80.0;
/// Published figures for the tests: 0-100 km/h (maker, measured), top speed, turning
/// circle.
pub const ROAD_0_100_MAKER: f64 = 10.9;
pub const ROAD_0_100_MEASURED: f64 = 12.69;
pub const ROAD_TOP_SPEED_KMH: f64 = 178.0;
pub const TURNING_CIRCLE: f64 = 10.3;
/// Published engine figures: 69.9 kW (95 cv) at 5500 rpm, 138.3 Nm (14.1 kgfm).
pub const ROAD_POWER_KW: f64 = 69.9;
pub const ROAD_POWER_RPM: f64 = 5500.0;
pub const ROAD_TORQUE_NM: f64 = 138.3;
/// Displacement [m³], bore and stroke [m] (database).
pub const DISPLACEMENT: f64 = 1.598e-3;
pub const BORE: f64 = 0.08207;
pub const STROKE: f64 = 0.0755;

/// The two trims.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trim {
    /// The road car as sold, with a 75 kg driver.
    Road,
    /// The race car of our specification, with an 80 kg driver.
    Cup,
}

/// Body lowering of the race car against the road car [m] (spec).
pub const LOWERING: f64 = 0.040;

// ---- Tyres ---------------------------------------------------------------------------

/// Road tyre 175/65 R14: unloaded radius (14 × 25.4 / 2 + 0.65 × 175) mm, section width.
pub const ROAD_RADIUS: f64 = 0.29155;
pub const ROAD_WIDTH: f64 = 0.175;
/// Road pressures [bar] (assumed: usual placard values for the class).
pub const ROAD_PRESSURE_FRONT: f64 = 2.1;
pub const ROAD_PRESSURE_REAR: f64 = 2.0;
/// The slick (our specification): 20.0 × 8.0-13, the long-standing 13 in club slick size
/// (13 in racing slicks are about 0.50-0.53 m across with sections of 180-200 mm; small
/// front-drive saloons in club racing run them on 7-8 in rims, the wheels the body's
/// arches take): 508 mm outside diameter, 203 mm section, about 178 mm of tread.
pub const SLICK_RADIUS: f64 = 0.254;
pub const SLICK_WIDTH: f64 = 0.203;
/// The slick's tread width [m].
pub const SLICK_TREAD: f64 = 0.178;
/// Rim diameter [m] and the slick's sidewall height (outside radius less the rim's).
pub const SLICK_RIM: f64 = 13.0 * 0.0254;
/// Ratio of the 13 in slick's size to the 14 in, 200/570 slick the rate and reference
/// load below were first estimated for, by the radial-rate law √(width × diameter) (the
/// same carcass construction and pressure: deflection at a load scales with the contact
/// patch's length and width).
pub fn slick_size_factor() -> f64 {
    (SLICK_WIDTH * 2.0 * SLICK_RADIUS / (0.200 * 0.570)).sqrt()
}
/// Slick hot pressure [bar] (assumed: slicks of this kind run about 1.8-2.1 bar hot).
pub const SLICK_PRESSURE: f64 = 1.9;

/// The slick's radial rate at `pressure` [bar] [N/m]: 230 kN/m at 1.9 bar hot for a
/// 200/570 R14 slick (assumed: makers' data for small racing slicks give about 190-300
/// kN/m), moved to this size by `slick_size_factor` (0.95: 219 kN/m); the stiff
/// low-profile sidewall carries 35 % independent of pressure (assumed) and the air the
/// rest, in proportion to pressure.
pub fn slick_k_radial(pressure: f64) -> f64 {
    230.0e3 * slick_size_factor() * (0.35 + 0.65 * pressure / SLICK_PRESSURE)
}

/// Radial rate at `pressure` [N/m] for a tyre of section width `width` and radius
/// `radius`: the city car's law (proportional to pressure and to √(width × outside
/// diameter), from the hatchback's derived 145/80 R13 rate). A low-profile slick's stiff
/// sidewall makes it stiffer than this (not represented; estimate).
pub fn k_radial(pressure: f64, width: f64, radius: f64) -> f64 {
    use crate::cars::hatchback_4x4 as h;
    let ref_size = 0.145 * 2.0 * h::TYRE_RADIUS;
    h::K_RADIAL_FRONT * pressure / h::PRESSURE_FRONT * (width * 2.0 * radius / ref_size).sqrt()
}

/// Cornering stiffness and rolling resistance against pressure: the city car's laws with
/// this tyre's reference pressure (C_α ∝ (p / p_ref)^n, f ∝ p^-0.4).
pub fn pressure_factor(pressure: f64, p_ref: f64, exponent: f64) -> f64 {
    (pressure / p_ref).powf(exponent)
}

/// Tyres the car can wear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TyreSet {
    /// The racing slick (race car).
    Slick,
    /// The road car's 175/65 R14 radial.
    Road,
}

impl TyreSet {
    pub const ALL: [TyreSet; 2] = [TyreSet::Slick, TyreSet::Road];

    pub fn name(self) -> &'static str {
        match self {
            TyreSet::Slick => "slick 20.0x8.0-13",
            TyreSet::Road => "175/65 R14 road",
        }
    }

    /// Front and rear at the set's usual pressures.
    pub fn tyres(self) -> (TyreParams, TyreParams) {
        match self {
            TyreSet::Slick => self.tyres_at(SLICK_PRESSURE, SLICK_PRESSURE),
            TyreSet::Road => self.tyres_at(ROAD_PRESSURE_FRONT, ROAD_PRESSURE_REAR),
        }
    }

    /// Front and rear at the given pressures [bar].
    pub fn tyres_at(self, front: f64, rear: f64) -> (TyreParams, TyreParams) {
        let f = match self {
            TyreSet::Slick => slick_tyre,
            TyreSet::Road => road_tyre,
        };
        (f(front), f(rear))
    }
}

/// The road car's 175/65 R14 radial (a period economy tyre) at `pressure` [bar]. No force
/// data found for it; estimates on the hatchback's road-tyre basis, moved to a 65-series
/// tyre of about 2000:
/// - reference load 3500 N (the car's static corner loads are 2.2-3.4 kN);
/// - peak friction 1.00 lateral / 1.05 longitudinal at the reference load, -0.15 per unit
///   of load above it (as the hatchback's);
/// - cornering coefficient 0.22 per degree at 2.1 bar (65-series radials of the time
///   about 0.20-0.25), pressure exponent 0.4; slip stiffness 18;
/// - relaxation lengths about 0.55 m lateral and 0.22 m longitudinal; rolling resistance
///   0.011 at 2.1 bar (a 2000s economy radial), ∝ p^-0.4.
pub fn road_tyre(pressure: f64) -> TyreParams {
    let base = crate::cars::hatchback_4x4::road_tyre(k_radial(pressure, ROAD_WIDTH, ROAD_RADIUS));
    let fz0 = 3500.0;
    let ky2 = 1.7;
    let coef = 0.22 * pressure_factor(pressure, ROAD_PRESSURE_FRONT, 0.4);
    let c_alpha = coef.to_degrees() * fz0;
    TyreParams {
        radius: ROAD_RADIUS,
        fz0,
        ky1: coef.to_degrees() / (2.0 * (1.0f64 / ky2).atan()).sin(),
        ky2,
        rolling_resistance: 0.011 * pressure_factor(pressure, ROAD_PRESSURE_FRONT, -0.4),
        carcass_ky: c_alpha / 0.55,
        carcass_kx: 18.0 * fz0 / 0.22,
        carcass_dx: 1200.0,
        carcass_dy: 600.0,
        trail0: 0.030,
        width: 0.155,
        // On soil: a period economy radial's rib-and-groove pattern, about 30 % void
        // (passenger road tyres 25-35 %; estimate, as the hatchback 4x4's road tyre).
        tread_soil: 0.30,
        ..base
    }
}

/// The racing slick at `pressure` [bar]. No force data was found for a slick of this
/// size; the published laboratory data of small racing slicks (13 in, measured on an
/// abrasive belt) show the features kept here, their levels moved to tarmac and to this
/// load range (estimates, flagged):
/// - reference load 3500 N for a 200/570 R14 slick, moved to this size by
///   `slick_size_factor` (3330 N: the smaller carcass reaches the same deflection and
///   working range at a smaller load); peak friction 1.55 lateral / 1.60 longitudinal at it
///   (slick-shod club saloons without aero corner at about 1.4-1.6 g), falling steeply
///   with load: -0.20 per unit of load above the reference (1.70 at 1750 N, 1.40 at
///   5250 N), steeper than a road tyre's (-0.15), as the belt data are;
/// - cornering coefficient 0.45 per degree at the reference load and 1.9 bar (a stiff
///   low-profile racing carcass; road tyres 0.2-0.3), its peak against load at 1.7 times
///   the reference, pressure exponent 0.3 (a stiff sidewall carries more of the side load
///   than the air); shape factor 1.75 and curvature -0.2: with that stiffness and
///   friction, a peak at about 7 degrees (the belt data's are at 4-7) and a sharper
///   fall-off beyond it than a road tyre's;
/// - slip stiffness 35 per unit slip of load, shape 1.65, curvature -0.2: a longitudinal
///   peak at about 10 % slip;
/// - relaxation lengths about 0.40 m lateral and 0.16 m longitudinal (stiff carcass;
///   0.45 and 0.18 for the 570 mm slick, scaled with the radius);
///   rolling resistance 0.016 at 1.9 bar (a soft, hysteretic compound: 0.015 on a 570 mm
///   slick, raised as diameter^-0.5 for the smaller one);
/// - radial rate from `slick_k_radial`; radial damping 300 N s/m (assumed: no figure
///   found; above the road tyres' 200-250 for the stiffer, more hysteretic carcass);
/// - camber thrust 0.60 of the load per radian and a friction loss of 2.0 per rad²
///   (assumed: no figure found; below the road tyres' 0.70-0.80 and 3.0, as a wide, flat
///   racing tread makes less thrust from camber and loses less grip to it);
/// - pneumatic trail 25 mm at the reference load, falling with slip at 10 per rad
///   (assumed: no figure found; the road tyres' 25-35 mm and 7-8 per rad, the shorter,
///   stiffer contact patch keeping it short and its faster fall-off bringing the peak
///   aligning moment to the slick's smaller peak slip angle).
pub fn slick_tyre(pressure: f64) -> TyreParams {
    let base = road_tyre(ROAD_PRESSURE_FRONT);
    let fz0 = 3500.0 * slick_size_factor();
    let ky2 = 1.7;
    let coef = 0.45 * pressure_factor(pressure, SLICK_PRESSURE, 0.3);
    let c_alpha = coef.to_degrees() * fz0;
    TyreParams {
        radius: SLICK_RADIUS,
        k_radial: slick_k_radial(pressure),
        c_radial: 300.0,
        fz0,
        cx: 1.65,
        mux: 1.60,
        mux_load: -0.20,
        ex: -0.2,
        kx: 35.0,
        kx_load: -0.10,
        cy: 1.75,
        muy: 1.55,
        muy_load: -0.20,
        ey: -0.2,
        ky1: coef.to_degrees() / (2.0 * (1.0f64 / ky2).atan()).sin(),
        ky2,
        camber_thrust: 0.60,
        muy_camber: 2.0,
        trail0: 0.025,
        trail_b: 10.0,
        rolling_resistance: 0.015 * (0.570 / (2.0 * SLICK_RADIUS)).sqrt() * pressure_factor(pressure, SLICK_PRESSURE, -0.4),
        carcass_ky: c_alpha / 0.40,
        carcass_kx: 35.0 * fz0 / 0.16,
        carcass_dx: 1500.0,
        carcass_dy: 800.0,
        width: SLICK_TREAD,
        // On soil: a dry racing slick has no grooves (no void, by design), so the whole
        // contact slides rubber on soil.
        tread_soil: 0.0,
        ..base
    }
}

// ---- Geometry --------------------------------------------------------------------------

/// Loaded wheel-centre heights [m]: the unloaded radius less the static deflection, the
/// mean corner load over the radial rate at the set pressure: road car about 19 mm (2.2-
/// 3.4 kN on the road tyre), race car about 11 mm (1.8-3.2 kN, mean 2.5, on the slick's
/// 219 kN/m). The rest test checks them.
pub fn wheel_centre_y(trim: Trim) -> f64 {
    match trim {
        Trim::Road => ROAD_RADIUS - 0.019,
        Trim::Cup => SLICK_RADIUS - 0.011,
    }
}

/// How the trim moves the road car's geometry: wheel-side points by `wheel` (the smaller
/// tyre), body points by `body` (that and the lowering).
#[derive(Clone, Copy, Debug)]
pub struct Shift {
    pub wheel: f64,
    pub body: f64,
}

pub fn shift(trim: Trim) -> Shift {
    let wheel = wheel_centre_y(trim) - wheel_centre_y(Trim::Road);
    match trim {
        Trim::Road => Shift { wheel, body: 0.0 },
        Trim::Cup => Shift { wheel, body: wheel - LOWERING },
    }
}

/// Front strut (road car, right side) [m]: top mount, the strut axis' lower point on the
/// carrier, lower ball joint. No drawing found: the steering axis is laid out to the
/// values usual for front-drive strut cars of the time (design texts and period data of
/// the class): kingpin inclination 13 deg (12-14), scrub radius -5 mm (small and negative,
/// as diagonally split brake circuits need; -15 to +10 usual), which gives a kingpin
/// offset at the hub of 58 mm (50-65 usual); caster about 2 deg. The axis meets the ground
/// 5 mm outboard of the tyre's centre plane (z 0.722 m) and runs up and inboard at
/// tan 13 deg: lower ball joint at 140 mm, top mount at 760 mm (estimates from the
/// layout); the strut's axis is taken as the steering axis (the usual strut layout).
/// The kinematics test prints the values the model has in both trims.
pub const KINGPIN_DEG: f64 = 13.0;
pub const SCRUB_DESIGN: f64 = -0.005;
pub const STRUT_TOP: Vector3<f64> = Vector3::new(1.200, 0.760, 0.5465);
pub const STRUT_LOWER: Vector3<f64> = Vector3::new(1.2160, 0.330, 0.6458);
pub const LOWER_BALL_JOINT: Vector3<f64> = Vector3::new(1.223, 0.140, 0.6897);
/// Tie rod: outer joint on the steering arm (behind the axle, rack on the bulkhead side)
/// and the inner joint's offset from the rack mount node (road car, right side). The
/// inner joint's height is where the road car's toe change in bump is smallest (found by
/// a search over its height; a designer's aim, no drawing found); the race car keeps it
/// (the kinematics test prints its toe curve).
pub const TIE_ROD_OUTER: Vector3<f64> = Vector3::new(1.090, 0.250, 0.670);
pub const TIE_ROD_INNER_OFFSET: Vector3<f64> = Vector3::new(0.0, 0.033, 0.100);

/// Camber plates of the race car (spec): the strut tops moved inboard, the carrier and
/// wheel turning about the lower ball joint, by this angle [deg] (negative: top inboard),
/// on top of the production -0.5 deg: -3.0 deg in all. Plates of this kind give 20-40 mm
/// of inboard travel; this takes about 27 mm.
pub const CAMBER_PLATE_DEG: f64 = -2.5;
/// Production front camber [deg] (assumed, usual for the class).
pub const FRONT_CAMBER_ROAD: f64 = -0.5;

/// Roll-centre correction of the race car (spec): extended lower ball joints, the ball
/// centre this much lower on the carrier [m]. Lowering a strut car 40 mm on its springs
/// tips the lower arms up towards the wheel and drops the front roll centre towards the
/// ground (the kinematics test prints it in both trims); club racers of this kind
/// commonly fit such joints with the lowering (kits give 20-30 mm; the 13 in wheel's
/// barrel leaves room for about the middle of that), restoring part of the arm's road
/// angle. Taken as 25 mm, with the kit's spacer lowering the tie-rod end as much.
pub const RC_JOINT_DROP: f64 = 0.025;

/// The lower ball joint in a trim: moved with the wheel by the trim's tyre and (race car)
/// lowered on the carrier by the roll-centre correction.
pub fn lower_ball_joint(trim: Trim) -> Vector3<f64> {
    let sh = shift(trim);
    let drop = if trim == Trim::Cup { RC_JOINT_DROP } else { 0.0 };
    LOWER_BALL_JOINT + Vector3::new(0.0, sh.wheel - drop, 0.0)
}

/// A point of the front corner (carrier, wheel, strut) in a trim: moved with the wheel
/// by the trim's tyre, then (race car) turned about the lower ball joint by the camber
/// plate.
pub fn front_point(trim: Trim, p: Vector3<f64>) -> Vector3<f64> {
    let sh = shift(trim);
    let q = p + Vector3::new(0.0, sh.wheel, 0.0);
    if trim == Trim::Road {
        return q;
    }
    let pivot = lower_ball_joint(trim);
    let a = CAMBER_PLATE_DEG.to_radians();
    let d = q - pivot;
    let (c, s) = (a.cos(), a.sin());
    pivot + Vector3::new(d.x, c * d.y - s * d.z, s * d.y + c * d.z)
}

/// Strut top in a trim: the lowering moves the body down along the strut axis (the top
/// slides down the axis on its threaded perch); then the camber plate turns the strut
/// about the lower ball joint.
pub fn strut_top(trim: Trim) -> Vector3<f64> {
    let sh = shift(trim);
    let axis = (STRUT_TOP - STRUT_LOWER).normalize();
    let top = STRUT_TOP + axis * ((sh.body - sh.wheel) / axis.y);
    front_point(trim, top)
}

/// Rear twist beam (road car, right side): bush centre, arm 450 mm long to the wheel
/// centre (estimate from the layout: the bushes in the floor's side members ahead of the
/// arches). The beam is an inverted channel welded across the arms 150 mm behind the
/// bushes (a third of the arm; estimate): web 100 mm, flanges 70 mm, 4 mm steel
/// (assumed). Its shear centre lies above the web by 3 b² / (h + 6 b) = 28 mm.
pub const BUSH: Vector3<f64> = Vector3::new(-0.773, 0.300, 0.560);
pub const BEAM_X: f64 = -0.773 - 0.150;
pub const BEAM_WEB: f64 = 0.100;
pub const BEAM_FLANGE: f64 = 0.070;
pub const BEAM_WALL: f64 = 0.004;
/// Height of the beam's web (top) at the road car's ride height [m] (estimate).
pub const BEAM_WEB_Y: f64 = 0.300;
/// Length of the beam between the arms [m].
pub const BEAM_LENGTH: f64 = 1.000;
/// Rear bar of the race car welded inside the beam: solid, 28 mm (spec): the middle of the
/// 25-30 mm usual on club racers of this kind (front-drive practice: the rear's share of
/// the roll stiffness at least the front's, with the front bar uprated as well).
pub const REAR_BAR: f64 = 0.028;
/// Share of the warping restraint's stiffening the welded ends actually give (assumed):
/// fully restrained ends are an upper bound, since the arms and the weld plates twist and
/// let the flanges warp in part; free warping (St Venant) the lower bound. Taken as half
/// way: the beam's rate lies between 0.4 and 2.7 kNm/rad by the two bounds.
pub const WARPING_RESTRAINT: f64 = 0.5;
/// Fore-aft (radial) rate of each rear arm's bush [N/m] (assumed: rubber pivot bushes of
/// twist-beam axles of this class are about 1-2 kN/mm radially; the race car keeps the
/// production bushes, as one-make rules usually require).
pub const BUSH_RADIAL_RATE: f64 = 1.5e6;

/// Shear modulus and Young's modulus of steel [Pa].
pub const G_STEEL: f64 = 79.3e9;
pub const E_STEEL: f64 = 206.0e9;

/// Shear centre offset of a channel from its web [m]: 3 b² / (h + 6 b).
pub fn channel_shear_centre(web: f64, flange: f64) -> f64 {
    3.0 * flange * flange / (web + 6.0 * flange)
}

/// Torsion rate [Nm/rad] of a thin-walled open channel of length `l` with both ends'
/// warping restrained (welded to the arms): St Venant G J / L raised by restrained
/// warping, K = G J / L / (1 − 2 tanh(λL/2) / (λL)), λ = √(G J / (E C_w)), J = Σ b t³ / 3,
/// C_w = t b³ h² (3 b + 2 h) / (12 (6 b + h)).
pub fn channel_torsion_rate(web: f64, flange: f64, wall: f64, l: f64) -> f64 {
    let j = (2.0 * flange + web) * wall.powi(3) / 3.0;
    let cw = wall * flange.powi(3) * web * web / 12.0 * (3.0 * flange + 2.0 * web) / (6.0 * flange + web);
    let gj = G_STEEL * j;
    let lam = (gj / (E_STEEL * cw)).sqrt();
    gj / l / (1.0 - 2.0 * (0.5 * lam * l).tanh() / (lam * l))
}

/// The beam's torsion rate as used [Nm/rad]: St Venant's plus `WARPING_RESTRAINT` of the
/// fully restrained value's excess over it.
pub fn beam_torsion_rate() -> f64 {
    let sv = channel_st_venant_rate(BEAM_WEB, BEAM_FLANGE, BEAM_WALL, BEAM_LENGTH);
    let full = channel_torsion_rate(BEAM_WEB, BEAM_FLANGE, BEAM_WALL, BEAM_LENGTH);
    sv + WARPING_RESTRAINT * (full - sv)
}

/// St Venant torsion rate of the open channel (free warping) [Nm/rad]: G J / L.
pub fn channel_st_venant_rate(web: f64, flange: f64, wall: f64, l: f64) -> f64 {
    G_STEEL * (2.0 * flange + web) * wall.powi(3) / 3.0 / l
}

/// Torsion rate of a solid round bar [Nm/rad]: G π d⁴ / (32 L).
pub fn bar_rate(d: f64, l: f64) -> f64 {
    G_STEEL * std::f64::consts::PI * d.powi(4) / (32.0 * l)
}

/// Front anti-roll bar as force per metre of left/right wheel travel difference [N/m]:
/// the bar's torsion rate over its lever squared, times the drop link's motion ratio
/// squared. Road car: 18 mm (assumed, the production part); race car: 22 mm (spec: the
/// uprated bars made for superminis of the time are 20-24 mm; the middle), in the
/// production mounts: active length 0.90 m, levers 0.20 m, the links on the struts at 0.85
/// of wheel travel (estimate).
pub const FRONT_BAR: f64 = 0.018;
pub const FRONT_BAR_RACE: f64 = 0.022;
pub fn front_arb_rate(trim: Trim) -> f64 {
    let d = if trim == Trim::Cup { FRONT_BAR_RACE } else { FRONT_BAR };
    bar_rate(d, 0.90) * (0.85f64 / 0.20).powi(2)
}

/// A point fixed in the rear arm, moved with the arm when the trim moves the bush: the
/// arm turns about the wheel centre's lateral axis until the bush sits at its new height.
pub fn arm_point(trim: Trim, p: Vector3<f64>) -> Vector3<f64> {
    let sh = shift(trim);
    let wc = Vector3::new(-WHEELBASE / 2.0, wheel_centre_y(Trim::Road), 0.0);
    // Bush relative to the wheel centre in the side view; the new bush height relative to
    // the (shifted) wheel centre.
    let (bx, by) = (BUSH.x - wc.x, BUSH.y - wc.y);
    let r = (bx * bx + by * by).sqrt();
    let by_new = by + (sh.body - sh.wheel);
    let a0 = by.atan2(bx);
    let a1 = by_new.atan2((r * r - by_new * by_new).sqrt() * bx.signum());
    let d = a1 - a0;
    let (px, py) = (p.x - wc.x, p.y - wc.y);
    let (c, s) = (d.cos(), d.sin());
    Vector3::new(wc.x + c * px - s * py, wc.y + sh.wheel + s * px + c * py, p.z)
}

// ---- Masses ------------------------------------------------------------------------------

/// One lumped mass of the sprung body: label, mass [kg], where it sits (frame nodes and
/// shares, summing to 1), and whether the road car and the race car carry it.
pub struct MassItem {
    pub label: &'static str,
    pub kg: f64,
    pub at: &'static [(&'static str, f64)],
    pub road: bool,
    pub cup: bool,
}

const fn item(label: &'static str, kg: f64, at: &'static [(&'static str, f64)], road: bool, cup: bool) -> MassItem {
    MassItem { label, kg, at, road, cup }
}

/// The sprung masses, item by item (estimates from typical component masses of the class;
/// the test checks each against an independent band). Node shares name symmetric pairs
/// (split equally) or one side ("_l"/"_r").
///
/// The race car's stripping follows the usual style of one-make club regulations for
/// production saloons (assumed): the interior fully stripped (seats, rear bench, carpets,
/// headlining, door cards, pillar and boot trims, parcel shelf, sound deadening; not the
/// underseal), heater, power steering, airbag, spare and jack out, bumper beams and foams
/// out; the dashboard moulding, door skins with their glass and winders, all glazing,
/// lights and the bumpers' outer skins retained.
pub const MASS_ITEMS: &[MassItem] = &[
    // Both trims.
    item("engine (iron block) dressed: manifolds, alternator, starter, flywheel, oil", 112.0, &[("EM_r", 0.40), ("AF", 0.25), ("AR", 0.35)], true, true),
    item("gearbox and final drive with oil", 38.0, &[("EM_l", 0.6), ("AR", 0.4)], true, true),
    item("engine and gearbox mounts and brackets", 6.0, &[("EM", 0.6), ("AR", 0.4)], true, true),
    item("radiator, fan, coolant", 9.0, &[("FB", 1.0)], true, true),
    item("bonnet, wings, headlamps", 16.0, &[("FT", 1.0)], true, true),
    item("tailgate with glass", 15.0, &[("RT", 0.6), ("RB", 0.4)], true, true),
    item("front doors: skins, glass, winders, locks (no cards)", 36.0, &[("AM", 0.5), ("BM", 0.3), ("BB", 0.1), ("SB", 0.1)], true, true),
    item("rear doors: skins, glass, winders, locks (no cards)", 29.0, &[("BM", 0.4), ("SR", 0.2), ("WA", 0.3), ("SB", 0.1)], true, true),
    item("windscreen, wipers", 13.0, &[("BT", 1.0)], true, true),
    item("dashboard moulding, cross beam, instruments", 14.0, &[("SC", 0.6), ("BT", 0.4)], true, true),
    item("steering column and rack", 8.0, &[("RK", 1.0)], true, true),
    item("fuel tank (empty), pump, lines", 8.0, &[("SR", 0.4), ("WU", 0.6)], true, true),
    item("brake servo, master cylinder, pedals", 7.0, &[("BT", 1.0)], true, true),
    item("brake and fuel pipes, cables, gear linkage, clips", 8.0, &[("TM", 0.4), ("SB", 0.3), ("BT", 0.3)], true, true),
    item("lights, washer, horn", 10.0, &[("FB", 0.3), ("RB", 0.3), ("SB", 0.4)], true, true),
    item("front subframe", 14.0, &[("AF", 0.5), ("AR", 0.5)], true, true),
    item("main loom, engine computer, fuse box", 12.0, &[("SC", 0.4), ("EM", 0.3), ("SB", 0.3)], true, true),
    item("engine oil top-up, brake and clutch fluid, washer fluid", 7.0, &[("EM_r", 0.6), ("FT", 0.4)], true, true),
    item("mirrors, handles", 4.0, &[("BM", 0.6), ("AM", 0.4)], true, true),
    item("rear quarter glass, rear lamps", 6.0, &[("CP", 0.5), ("RT", 0.5)], true, true),
    item("undertray, splash and heat shields, wheel-arch liners", 7.0, &[("FB", 0.4), ("TM", 0.3), ("WA", 0.3)], true, true),
    item("bumper skins and mounts", 6.0, &[("FB", 0.55), ("RB", 0.45)], true, true),
    // Road car only (removed for racing).
    item("exhaust system", 14.0, &[("TM", 0.5), ("RN", 0.5)], true, false),
    item("front bumper beam and foam", 4.0, &[("FB", 1.0)], true, false),
    item("rear bumper beam and foam", 3.0, &[("RB", 1.0)], true, false),
    item("battery (production)", 14.0, &[("FT_l", 1.0)], true, false),
    item("passenger seat", 17.0, &[("SB_r", 0.4), ("TM", 0.3), ("BM_r", 0.3)], true, false),
    item("driver's seat (production)", 17.0, &[("SB_l", 0.4), ("TM", 0.3), ("BM_l", 0.3)], true, false),
    item("rear bench", 16.0, &[("SR", 0.4), ("WU", 0.3), ("WA", 0.3)], true, false),
    item("seat belts", 4.0, &[("BM", 0.6), ("TM", 0.4)], true, false),
    item("carpets and underlay", 10.0, &[("TF", 0.3), ("TM", 0.4), ("WU", 0.3)], true, false),
    item("headlining", 3.0, &[("BP", 0.5), ("CP", 0.5)], true, false),
    item("door cards", 7.0, &[("BM", 0.6), ("AM", 0.2), ("WA", 0.2)], true, false),
    item("pillar and boot trims, parcel shelf", 9.0, &[("SR", 0.3), ("CP", 0.3), ("RT", 0.2), ("BP", 0.2)], true, false),
    item("sound deadening: bitumen pads, bulkhead and bonnet insulation", 14.0, &[("TF", 0.3), ("TM", 0.3), ("WU", 0.2), ("BT", 0.2)], true, false),
    item("spare wheel, jack, tools", 15.0, &[("RC", 0.6), ("RN", 0.4)], true, false),
    item("power steering pump, reservoir, lines", 7.0, &[("EM_r", 0.5), ("RK", 0.5)], true, false),
    item("heater, blower and ducts", 7.0, &[("SC", 1.0)], true, false),
    item("airbag steering wheel", 3.0, &[("SC", 1.0)], true, false),
    item("fuel, full 42 l", 31.0, &[("SR", 0.35), ("WU", 0.65)], true, false),
    item("road driver", ROAD_DRIVER, &[("SB_l", 0.13), ("TM", 0.24), ("TF", 0.03), ("BM_l", 0.47), ("AM_l", 0.13)], true, false),
    // Race car only (added).
    item("tubular 4-2-1 exhaust", 10.0, &[("TM", 0.5), ("RN", 0.5)], false, true),
    item("light battery", 7.0, &[("FT_l", 1.0)], false, true),
    item("roll cage (welded, multi-point)", 48.0, &[("BB", 0.15), ("AP", 0.15), ("BP", 0.20), ("SB", 0.15), ("SR", 0.15), ("WA", 0.10), ("BM", 0.10)], false, true),
    item("race seat and mounts, harness", 12.0, &[("SB_l", 0.4), ("TM", 0.3), ("BM_l", 0.3)], false, true),
    item("race steering wheel, quick release", 1.5, &[("SC", 1.0)], false, true),
    item("extinguisher, cut-off, tow eyes, window net", 7.0, &[("TM", 0.5), ("BT", 0.2), ("FB", 0.15), ("RB", 0.15)], false, true),
    item("fuel, 20 l", 15.0, &[("SR", 0.35), ("WU", 0.65)], false, true),
    item("race driver with suit and helmet", RACE_DRIVER, &[("SB_l", 0.13), ("TM", 0.24), ("TF", 0.03), ("BM_l", 0.47), ("AM_l", 0.13)], false, true),
];

/// Body in white (the welded steel shell with its closures' hinges, sealer and paint, not
/// the doors, bonnet or tailgate) [kg]: assumed, the middle of the 220-260 kg usual for a
/// five-door shell of this size. The beam model's steel is part of it; the rest is spread
/// over the shell's nodes.
pub const BODY_IN_WHITE: f64 = 240.0;

/// The road car's mass not found by the itemisation: the published kerb mass plus the
/// driver less the items, the body in white and the unsprung masses [kg]. Spread like the
/// shell; nothing says what it is, so the race car keeps it (the rest test prints the race
/// car's mass with it stripped in the interior's proportion as well).
pub fn remainder() -> f64 {
    let items: f64 = MASS_ITEMS.iter().filter(|it| it.road).map(|it| it.kg).sum();
    KERB_MASS + ROAD_DRIVER - items - BODY_IN_WHITE - 2.0 * FRONT_CORNER_MASS - 2.0 * REAR_HALF_MASS
}

/// Steel mass of the beam model's members and panels [kg] (as `FrameModel` sums it).
pub fn structure_mass(def: &FrameDef, p: &FrameParams) -> f64 {
    use crate::fem::Section;
    let main = Section::square(p.main_size, p.main_wall);
    let sec = Section::round(p.secondary_size, p.secondary_wall);
    let mut m = 0.0;
    for &(a, b, kind) in &def.tubes {
        let area = if kind == TubeKind::Main { main.area } else { sec.area };
        m += p.steel.rho * area * (def.nodes[b] - def.nodes[a]).norm();
    }
    for c in &def.panels {
        let x = |i: usize| def.nodes[c[i]];
        m += p.panel_material.rho * 0.5 * ((x(2) - x(0)).cross(&(x(3) - x(1)))).norm() * p.panel_thickness;
    }
    m
}

/// Unsprung masses [kg] per front corner and per rear half-axle (estimate): front: hub
/// carrier and strut, hub, disc and caliper, wheel and tyre, half the lower arm and the
/// drive shaft; rear: arm, half the beam, stub axle, drum, wheel and tyre, halves of the
/// spring and damper. The race car's alloy wheels and slicks weigh about the same as the
/// road car's steel wheels and radials (estimate).
pub const FRONT_CORNER_MASS: f64 = 37.0;
pub const REAR_HALF_MASS: f64 = 33.0;

// ---- The car -----------------------------------------------------------------------------

/// The race car on slicks (the default).
pub fn params() -> CarParams {
    params_with(Trim::Cup, TyreSet::Slick, SLICK_PRESSURE, SLICK_PRESSURE)
}

/// The road car as sold on its road tyres, with a 75 kg driver (for checks against road
/// tests).
pub fn road_trim() -> CarParams {
    params_with(Trim::Road, TyreSet::Road, ROAD_PRESSURE_FRONT, ROAD_PRESSURE_REAR)
}

/// A trim on a tyre set at the given pressures [bar].
pub fn params_with(trim: Trim, tyres: TyreSet, p_front: f64, p_rear: f64) -> CarParams {
    let (tyre_front, tyre_rear) = tyres.tyres_at(p_front, p_rear);
    let v = Vector3::new;
    let cup = trim == Trim::Cup;
    let sh = shift(trim);
    let xf = WHEELBASE / 2.0;
    let xr = -WHEELBASE / 2.0;
    let wc = wheel_centre_y(trim);
    let top = strut_top(trim);
    let fp = |p: Vector3<f64>| front_point(trim, p);
    let axis = (top - fp(STRUT_LOWER)).normalize();
    // The beam's shear centre in the side view (road car), moved with the arm.
    let shear = arm_point(trim, v(BEAM_X, BEAM_WEB_Y + channel_shear_centre(BEAM_WEB, BEAM_FLANGE), 0.0));
    let beam = beam_torsion_rate();
    let torsion_rate = if cup { beam + bar_rate(REAR_BAR, BEAM_LENGTH) } else { beam };
    CarParams {
        max_step: 0.001,
        n_flex: 6,
        flex_cap_hz: 150.0,
        modal_damping: 0.03,
        gravity: 9.81,
        body: body(trim),
        frame_params: frame_params(trim),
        wheelbase: WHEELBASE,
        track_front: TRACK_FRONT,
        track_rear: TRACK_REAR,
        front: Axle {
            suspension: Suspension::MacPherson(MacPherson {
                wheel_centre: fp(v(xf, wheel_centre_y(Trim::Road), TRACK_FRONT / 2.0)),
                lower_ball_joint: lower_ball_joint(trim),
                // Race car: the roll-centre kit's spacer under the tie-rod end, as long as the ball
                // joint's extension, keeps the arm and the tie rod parallel (bump steer).
                tie_rod_outer: fp(TIE_ROD_OUTER) - v(0.0, if cup { RC_JOINT_DROP } else { 0.0 }, 0.0),
                lower_front_node: "AF".into(),
                lower_rear_node: "AR".into(),
                rack_node: "RK".into(),
                tie_rod_inner_offset: TIE_ROD_INNER_OFFSET,
                top_node: "ST".into(),
                strut_lower: fp(STRUT_LOWER),
                // Lower spring seat 0.26 m below the top mount on the strut axis (road);
                // the race car's shorter spring sits as far below its lowered top.
                spring_seat: top - axis * 0.26,
                // As the hatchback's (assumed): PTFE-lined guide and piston band.
                friction: StrutFriction { mu: 0.06, top_to_guide: 0.20, guide_to_piston: 0.18, v0: 0.01 },
                mass: FRONT_CORNER_MASS,
                cg: fp(v(xf, wheel_centre_y(Trim::Road), 0.670)),
                inertia: v(0.55, 0.55, 0.18),
            }),
            static_camber_deg: FRONT_CAMBER_ROAD + if cup { CAMBER_PLATE_DEG } else { 0.0 },
            static_toe_in_deg: if cup { -0.10 } else { 0.0 },
            caster_adjust_deg: 0.0,
        },
        rear: Axle {
            suspension: Suspension::TwistBeam(TwistBeam {
                wheel_centre: v(xr, wc, TRACK_REAR / 2.0),
                bush_node: "TB".into(),
                shear_centre: shear,
                torsion_rate,
                bush_radial_rate: BUSH_RADIAL_RATE,
                // Coil spring on the arm 90 mm ahead of the wheel centre, under the floor's
                // side member; damper behind the axle, leaning slightly (estimate).
                spring_body: arm_point(trim, v(-1.133, 0.235, 0.560)),
                spring_node: "SP".into(),
                damper_body: arm_point(trim, v(-1.300, 0.230, 0.600)),
                damper_node: "DT".into(),
                mass: REAR_HALF_MASS,
                cg: arm_point(trim, v(-1.150, 0.272, 0.590)),
                inertia: v(0.70, 0.75, 0.25),
            }),
            static_camber_deg: if cup { -1.5 } else { -1.0 },
            static_toe_in_deg: if cup { 0.15 } else { 0.10 },
            caster_adjust_deg: 0.0,
        },
        // Road: coil sized for about 1.3 Hz (22 kN/m, assumed); damper 1100 / 2200 N s/m
        // (assumed). Race: 60 kN/m; dampers about 0.3 / 0.6 of critical at the wheel.
        front_coilover: CoilOver {
            rate: if cup { 60_000.0 } else { 22_000.0 },
            bump_damping: if cup { 2_500.0 } else { 1_100.0 },
            rebound_damping: if cup { 5_000.0 } else { 2_200.0 },
            bump_gap: if cup { 0.040 } else { 0.070 },
            bump_rate: 100_000.0,
            droop_gap: if cup { 0.060 } else { 0.090 },
            droop_rate: 300_000.0,
            perch_offset: 0.0,
        },
        // Road: coil sized for about 1.5 Hz (25 kN/m, assumed); damper 700 / 1400 N s/m
        // (assumed). Race: 70 kN/m; dampers about 0.3 / 0.6 of critical at the wheel.
        rear_coilover: CoilOver {
            rate: if cup { 70_000.0 } else { 25_000.0 },
            bump_damping: if cup { 1_200.0 } else { 700.0 },
            rebound_damping: if cup { 2_400.0 } else { 1_400.0 },
            bump_gap: if cup { 0.040 } else { 0.070 },
            bump_rate: 100_000.0,
            droop_gap: if cup { 0.060 } else { 0.090 },
            droop_rate: 300_000.0,
            perch_offset: 0.0,
        },
        front_arb: front_arb_rate(trim),
        // The twist beam's torsion (and the race car's bar inside it) is in the axle.
        rear_arb: 0.0,
        tyre_front,
        tyre_rear,
        rim: match tyres {
            // Section heights 114 mm (road) and 89 mm (slick); bottoming at 85 %.
            TyreSet::Road => Rim { bottoming: 0.097, k: 1.0e6, c: 3.0e3, mu: 0.5, max: 45.0e3 },
            TyreSet::Slick => Rim { bottoming: 0.85 * (SLICK_RADIUS - SLICK_RIM / 2.0), k: 1.0e6, c: 3.0e3, mu: 0.5, max: 45.0e3 },
        },
        engine: if cup { cup_engine() } else { road_engine() },
        drive: DriveLayout {
            // Transverse engine, two spur stages: the crank turns as the wheels (about −Z).
            crank_axis: -Vector3::z(),
            engine_mounts: ["EM_r", "EM_l", "AR_r", "AR_l"].map(String::from).to_vec(),
            driven_axle: 0,
            drive: FinalDrive { diff: DiffKind::Open, mount: DiffMount::Body(["EM_r", "EM_l", "AR_r", "AR_l"].map(String::from).to_vec()) },
            transfer: None,
        },
        driveline: driveline(trim),
        brakes: brakes(trim),
        aero: Aero {
            rho: 1.225,
            cda: DRAG_COEFFICIENT * FRONTAL_AREA,
            // No lift data: small lift on both axles (assumed).
            cla_front: 0.06,
            cla_rear: 0.10,
            centre_of_pressure: v(0.10, 0.60 + sh.body, 0.0),
        },
        // Rack travel from the turning circle, 10.3 m (see the kinematics test); 3.0
        // turns lock to lock (assumed). Arms behind the axle: the rack moves left for a
        // right turn (negative).
        steering: Steering { rack_travel: STEER_TRAVEL, rack_per_rad: -2.0 * STEER_TRAVEL / (3.0 * std::f64::consts::TAU), tau: 0.03 },
        cross_weight: 0.5,
        start_gear: 1,
        settle_time: 3.0,
    }
}

/// Rack travel at full lock [m] (set from the turning circle).
pub const STEER_TRAVEL: f64 = 0.0615;
/// Drag coefficient and frontal area (database; how they were measured is not stated).
/// The race car is given the same (its wider slicks and lower stance not accounted).
pub const DRAG_COEFFICIENT: f64 = 0.34;
pub const FRONTAL_AREA: f64 = 1.86;

// ---- Engines -------------------------------------------------------------------------

/// The road engine: 95 cv at 5500 rpm, 138 Nm (published), the peak at 4250 rpm
/// (assumed) and the curve elsewhere an estimate (a two-valve engine with a mild cam:
/// broad, falling about 7 % per 500 rpm above the power peak).
pub fn road_engine() -> EngineParams {
    EngineParams {
        id: "1.6r",
        name: "1.6 eight-valve / 95 cv",
        wot: vec![
            (0.0, 70.0),     // estimate
            (500.0, 85.0),   // estimate
            (1000.0, 100.0), // estimate
            (1500.0, 112.0), // estimate
            (2000.0, 121.0), // estimate
            (2500.0, 128.0), // estimate
            (3000.0, 133.0), // estimate
            (3500.0, 136.5), // estimate
            (4250.0, 138.3), // published peak (its speed assumed)
            (5000.0, 131.0), // estimate
            (5500.0, 121.4), // published peak power
            (6000.0, 110.0), // estimate
            (6500.0, 96.0),  // estimate
            (7000.0, 80.0),  // estimate
        ],
        // The roadster's closed-throttle friction and pumping scaled by displacement.
        friction: [9.6, 0.020, 1.6e-5],
        inertia: 0.12,
        idle_rpm: 850.0,
        idle_base: 0.12,
        idle_gain: 0.6,
        idle_max: 0.40,
        limiter_rpm: 6300.0,
        limiter_band: 100.0,
        manifold_tau: 0.05,
        throttle_flow_k: 0.5,
        cylinders: 4,
        firing_deg: &crate::engine::FIRING_I4,
    }
}

/// Air density at 25 °C [kg/m³], petrol's lower heating value [J/kg] and the
/// full-power air-fuel ratio (λ ≈ 0.88).
pub const AIR_DENSITY: f64 = 1.184;
pub const FUEL_LHV: f64 = 44.0e6;
pub const POWER_AFR: f64 = 12.8;
/// Gross indicated efficiency at 9.5:1 [-] (assumed: the usual 0.35-0.40 of a two-valve
/// engine at full load). The road engine's published torque and power then give its
/// volumetric efficiency (`road_volumetric_efficiency`), the model's check.
pub const ETA_IND_ROAD: f64 = 0.37;
pub const CR_ROAD: f64 = 9.5;
pub const CR_CUP: f64 = 11.5;

/// Indicated efficiency at compression ratio `cr` from the road engine's, scaled by the
/// air-standard Otto efficiency with γ = 1.3 (a fuel-air cycle's effective value).
pub fn eta_ind(cr: f64) -> f64 {
    ETA_IND_ROAD * (1.0 - cr.powf(-0.3)) / (1.0 - CR_ROAD.powf(-0.3))
}

/// Friction and pumping mean effective pressure at wide-open throttle [Pa]:
/// 0.80 + 0.08 N + 0.03 N² bar, N in thousands of rpm (assumed: motored strip-down
/// measurements of roller-follower four-cylinder engines of 1.4-2.0 l give about 1.1 bar
/// at 2000 rpm and 2.2-2.6 bar at 6000; this passes through 1.08 and 2.36, and gives 2.83
/// at 7000). The older textbook correlation for sliding-follower engines (0.97 + 0.15 N +
/// 0.05 N²) gives 4.5 bar at 7000, too high for this valve train.
pub fn fmep(rpm: f64) -> f64 {
    let n = rpm / 1000.0;
    (0.80 + 0.08 * n + 0.03 * n * n) * 1e5
}

/// Volumetric efficiency of the race engine against speed [-] (estimate), from the road
/// engine's (0.83 at its 4250 rpm torque peak and 0.78 at 5500, from its published figures
/// through the model; the test prints them): the race cam, ported head and 4-2-1 exhaust
/// raise the peak by 12 % (the usual 10-15 % such work gives a two-valve engine) to 0.93
/// and move it about 1000 rpm up; above it the retained production throttle body and
/// plenum manifold, whose runners are tuned for the road engine's mid-range, limit the
/// filling: down about 4 % per 500 rpm. The overlap costs low-speed filling.
pub const CUP_VE: [(f64, f64); 12] = [
    (1000.0, 0.62),
    (2000.0, 0.68),
    (3000.0, 0.76),
    (3500.0, 0.81),
    (4000.0, 0.86),
    (4500.0, 0.90),
    (5000.0, 0.925),
    (5500.0, 0.93),
    (6000.0, 0.90),
    (6500.0, 0.865),
    (7000.0, 0.83),
    (7500.0, 0.79),
];

/// Volumetric efficiency with a free intake (a freer specification, not the default):
/// individual throttles on tuned runners and a cam to suit. Ram and wave tuning take a
/// two-valve engine above 1 around the tuned speed (well-developed examples reach about
/// 1.05); estimate: 1.04 at 6500 rpm, falling either side, weaker low down.
pub const FREE_INTAKE_VE: [(f64, f64); 13] = [
    (1000.0, 0.58),
    (2000.0, 0.64),
    (3000.0, 0.72),
    (3500.0, 0.78),
    (4000.0, 0.84),
    (4500.0, 0.89),
    (5000.0, 0.95),
    (5500.0, 1.00),
    (6000.0, 1.03),
    (6500.0, 1.04),
    (7000.0, 1.02),
    (7500.0, 0.97),
    (8000.0, 0.90),
];

/// Brake torque [Nm] from volumetric efficiency `ve` at `rpm` and compression ratio `cr`:
/// BMEP = η_ind · VE · ρ · LHV / AFR − FMEP, T = BMEP V_d / (4π).
pub fn torque_from_ve(ve: f64, rpm: f64, cr: f64) -> f64 {
    let imep = eta_ind(cr) * ve * AIR_DENSITY * FUEL_LHV / POWER_AFR;
    (imep - fmep(rpm)) * DISPLACEMENT / (4.0 * std::f64::consts::PI)
}

/// The road engine's volumetric efficiency at a published point, from its torque: the
/// inverse of `torque_from_ve`.
pub fn road_volumetric_efficiency(torque: f64, rpm: f64) -> f64 {
    let bmep = torque * 4.0 * std::f64::consts::PI / DISPLACEMENT;
    (bmep + fmep(rpm)) / (eta_ind(CR_ROAD) * AIR_DENSITY * FUEL_LHV / POWER_AFR)
}

fn race_engine(ve: &[(f64, f64)], id: &'static str, name: &'static str, limit: f64) -> EngineParams {
    let mut wot = vec![(0.0, 0.6 * torque_from_ve(ve[0].1, 1000.0, CR_CUP)), (500.0, 0.85 * torque_from_ve(ve[0].1, 1000.0, CR_CUP))];
    for &(rpm, v) in ve {
        wot.push((rpm, torque_from_ve(v, rpm, CR_CUP)));
    }
    EngineParams {
        id,
        name,
        wot,
        friction: [9.6, 0.020, 1.6e-5],
        // Lightened flywheel (spec): crank, flywheel and clutch.
        inertia: 0.09,
        idle_rpm: 1100.0,
        idle_base: 0.14,
        idle_gain: 0.6,
        idle_max: 0.40,
        limiter_rpm: limit,
        limiter_band: 100.0,
        manifold_tau: 0.04,
        throttle_flow_k: 0.5,
        cylinders: 4,
        firing_deg: &crate::engine::FIRING_I4,
    }
}

/// The race engine (the default specification: production throttle body and manifold
/// frozen): the torque table from `CUP_VE` through `torque_from_ve` at 11.5:1. Not scaled
/// to any target. Rev limit 7200 rpm (solid lash adjusters and stiffer valve springs;
/// mean piston speed 18.1 m/s, inside the 18-20 m/s club engines of this stroke run).
pub fn cup_engine() -> EngineParams {
    race_engine(&CUP_VE, "1.6c", "1.6 eight-valve / race", 7200.0)
}

/// The freer specification's engine (individual throttles on tuned runners,
/// `FREE_INTAKE_VE`), limit 7500 rpm (18.9 m/s). Not used by `params()`.
pub fn cup_engine_free_intake() -> EngineParams {
    race_engine(&FREE_INTAKE_VE, "1.6f", "1.6 eight-valve / race, free intake", 7500.0)
}

pub fn driveline(trim: Trim) -> DrivelineParams {
    let cup = trim == Trim::Cup;
    DrivelineParams {
        // The gearbox family's 1.6 ratios (guide; this car's own listing not found).
        ratios: vec![3.58, 1.93, 1.28, 0.95, 0.76],
        reverse: 3.62,
        // The production final drive in both (spec): on the 13 in slick it gives the race
        // car about the overall gearing a 4.25 final gave on a 14 in tyre.
        final_drive: 3.82,
        // Transverse two-shaft box, every gear indirect.
        efficiency_indirect: 0.92,
        efficiency_direct: 0.92,
        direct_gear: None,
        spin_loss: 0.03,
        // About 1.5 times peak torque (road), a race clutch (about 1.7 times; assumed).
        clutch_capacity: if cup { 270.0 } else { 210.0 },
        auto_clutch: true,
        launch_bite_rpm: if cup { 2500.0 } else { 1300.0 },
        launch_full_rpm: if cup { 4500.0 } else { 2800.0 },
        drive_lo_rpm: if cup { 1200.0 } else { 900.0 },
        drive_hi_rpm: if cup { 1700.0 } else { 1300.0 },
        sync_rpm: 100.0,
        takeup_slip_rpm: 1200.0,
        lsd_preload: 0.0,
        lsd_ramp: 0.0,
        lsd_ramp_coast: 0.0,
        lsd_viscous: 0.0,
        lsd_viscous_max: 0.0,
        constraint_tau: 0.004,
        upshift_cut: if cup { 0.15 } else { 0.25 },
        downshift_neutral: 0.15,
        engage_time: if cup { 0.15 } else { 0.25 },
        auto_blip: true,
        upshift_sync_cut: 0.5,
        // Wheel and tyre, hub, disc or drum, half shaft (estimate): the wheel and tyre about
        // 0.6 of it on the road car's 14 in steel wheels and radials; the race car's 13 in
        // alloys and slicks weigh about the same with their mass at a smaller radius, so
        // that share scales with the radius squared (0.76).
        wheel_inertia_front: if cup { 0.75 * (0.4 + 0.6 * (SLICK_RADIUS / ROAD_RADIUS).powi(2)) } else { 0.75 },
        wheel_inertia_rear: if cup { 0.68 * (0.4 + 0.6 * (SLICK_RADIUS / ROAD_RADIUS).powi(2)) } else { 0.68 },
        crash_box: None,
    }
}

/// Brake hardware: ventilated front discs and rear drums (database: kinds); sizes,
/// hydraulics and linings assumed.
pub mod brake_hw {
    /// Line pressure at full pedal with the vacuum servo [Pa] (assumed: about the
    /// servo's run-out in a hard stop).
    pub const LINE_PRESSURE: f64 = 110.0e5;
    /// Front: 240 mm ventilated disc, pad height 40 mm, single 54 mm piston, floating
    /// caliper (assumed).
    pub const DISC_RADIUS: f64 = 0.120;
    pub const PAD_HEIGHT: f64 = 0.040;
    pub const FRONT_PISTON: f64 = 0.054;
    /// Rear: 180 mm drums, 17.5 mm wheel cylinders (assumed).
    pub const DRUM_RADIUS: f64 = 0.090;
    pub const WHEEL_CYLINDER: f64 = 0.0175;
    /// Pad and lining friction (assumed): road organic pads 0.38, race pads 0.48; road
    /// shoe factor 2.0 (leading-trailing at mu 0.38), competition linings 2.3 (at about
    /// mu 0.45).
    pub const MU_ROAD: f64 = 0.38;
    pub const MU_RACE: f64 = 0.48;
    pub const SHOE_FACTOR_ROAD: f64 = 2.0;
    pub const SHOE_FACTOR_RACE: f64 = 2.3;
    /// The race car's handbrake lever, grip to cable pin (an assumed part, chosen at the
    /// owner's request after driving the car with the production lever, from no car's
    /// documents: an upright competition lever in place of the production floor lever,
    /// its grip about 400 mm from the pivot and the pin about 45 mm, on the production
    /// cables and drums). The production lever (`handbrake_hw::LEVER_RATIO`, 7 to 1) does
    /// not lock the loaded outside slick in a turn; the road trim keeps it. The cables
    /// carry 3600 N at the pin against 2800 N, and each shoe gets 4914 N, 1.7 times the
    /// wheel cylinder's most at full pedal; their stretch is not modelled.
    pub const HANDBRAKE_LEVER_RACE: f64 = 9.0;

    fn area(d: f64) -> f64 {
        std::f64::consts::PI / 4.0 * d * d
    }
    /// Front brake torque per wheel at full pedal [Nm]: 2 μ p A r_eff.
    pub fn front_torque(mu: f64) -> f64 {
        2.0 * mu * LINE_PRESSURE * area(FRONT_PISTON) * (DISC_RADIUS - PAD_HEIGHT / 2.0)
    }
    /// Rear brake torque per wheel at full pedal [Nm]: shoe factor × p A × r.
    pub fn rear_torque(shoe_factor: f64) -> f64 {
        shoe_factor * LINE_PRESSURE * area(WHEEL_CYLINDER) * DRUM_RADIUS
    }
}

/// The race car's rear-line proportioning valve: rear pressure over front (spec), set as
/// a race engineer sets it on a test day, by stab stops: the highest knob step (0.05 apart)
/// at which no rear wheel locks in full-pedal stops from 100 and 80 km/h (the pedal
/// applied at once, in 0.05 s and in 0.2 s; in gear and in neutral), then one step back
/// for margin (tyre wear, temperature, bumps). On this car the highest clean step is 0.40
/// (at 0.45 the lighter rear wheel locks for up to 0.05 s in the slower stabs), so 0.35:
/// about 93 % of the brake torque in front. The quasi-static bound `rear_valve_for`
/// (fronts first, the lightest rear wheel at most 90 % of its grip when the lighter front
/// locks) allows more, about 0.54; it misses the full pedal's further rise of the rear
/// torque once the fronts have locked and the pitch transient, which in the slower stabs
/// takes the lighter rear wheel's load to nothing for a moment just after the fronts
/// lock. The braking test redoes the stab stops and checks both.
pub const CUP_REAR_VALVE: f64 = 0.35;

/// Largest rear-line valve setting (rear over front pressure) at which the front wheels
/// lock first: as the pedal rises, the lighter front wheel reaches its peak braking
/// force (`tyre.mu_x` at its load, with the longitudinal load transfer m a h / L shared
/// equally by the sides) while the lightest rear wheel uses at most `1 − margin` of its
/// own. `loads` static corner loads FL, FR, RL, RR [N]; `t_front`, `t_rear` the brake
/// torques per wheel at full pedal and full rear pressure [Nm]; `r` the rolling radius.
#[allow(clippy::too_many_arguments)]
pub fn rear_valve_for(loads: [f64; 4], mass: f64, cg_h: f64, wheelbase: f64, t_front: f64, t_rear: f64, r: f64, tyre: &TyreParams, margin: f64) -> f64 {
    let util = |valve: f64| {
        // Pedal at which the lighter front wheel locks (bisection), and the lightest rear
        // wheel's use of its grip there.
        let (mut lo, mut hi) = (0.0, 3.0);
        let mut rear_use = 0.0;
        for _ in 0..60 {
            let p = 0.5 * (lo + hi);
            let (ff, fr) = (p * t_front / r, p * valve * t_rear / r);
            let a = 2.0 * (ff + fr) / mass;
            let dt = mass * a * cg_h / wheelbase / 2.0;
            let fz_f = loads[0].min(loads[1]) + dt;
            let fz_r = (loads[2].min(loads[3]) - dt).max(1.0);
            rear_use = fr / (tyre.mu_x(fz_r) * fz_r);
            if ff < tyre.mu_x(fz_f) * fz_f {
                lo = p;
            } else {
                hi = p;
            }
        }
        rear_use
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..60 {
        let v = 0.5 * (lo + hi);
        if util(v) <= 1.0 - margin {
            lo = v;
        } else {
            hi = v;
        }
    }
    lo
}

pub fn brakes(trim: Trim) -> BrakeParams {
    use brake_hw as b;
    // Road car: one line pressure front and rear (its load-sensing rear valve is not
    // modelled; the front wheels lock first anyway, see the braking test). Race car: the
    // rear line through the proportioning valve. Handbrake on the rear drums by lever and
    // cables (`handbrake_hw`, an estimated linkage; the valve is in the hydraulic line and
    // does not touch it): about 688 Nm per wheel on the road linings with the production
    // lever, about 1017 Nm on the race linings with the race car's longer lever
    // (`HANDBRAKE_LEVER_RACE`, an assumed part), which locks both rear slicks in a turn
    // as well (see `tests/handbrake.rs`).
    use crate::driveline::handbrake_hw as h;
    let (f, r, shoe, lever) = match trim {
        Trim::Road => (
            b::front_torque(b::MU_ROAD),
            b::rear_torque(b::SHOE_FACTOR_ROAD),
            b::SHOE_FACTOR_ROAD,
            h::LEVER_RATIO,
        ),
        Trim::Cup => (
            b::front_torque(b::MU_RACE),
            CUP_REAR_VALVE * b::rear_torque(b::SHOE_FACTOR_RACE),
            b::SHOE_FACTOR_RACE,
            b::HANDBRAKE_LEVER_RACE,
        ),
    };
    BrakeParams {
        front_max: f,
        rear_max: r,
        handbrake_max: h::drum_torque_with(lever, shoe, b::DRUM_RADIUS),
        handbrake_axle: 1,
    }
}

// ---- Body ----------------------------------------------------------------------------

/// Sections of the equivalent beam frame, as the hatchback's: sized to the assumed torsional
/// stiffness (about 9000 Nm/deg road, 13500 with the cage; see the module header).
pub fn frame_params(trim: Trim) -> FrameParams {
    let cup = trim == Trim::Cup;
    FrameParams {
        steel: Material::STEEL,
        panel_material: Material::STEEL,
        main_size: 0.055,
        main_wall: if cup { 0.00155 } else { 0.0011 },
        secondary_size: 0.038,
        secondary_wall: if cup { 0.0011 } else { 0.0008 },
        panel_thickness: if cup { 0.00028 } else { 0.00020 },
    }
}

pub fn body(trim: Trim) -> Body {
    Body {
        frame: frame(trim),
        twist_nodes: ["ST".into(), "SP".into()],
        contact: BodyContact {
            // Underbody: front crossmember, sump (10 mm below the subframe's front
            // pivots), sills, floor, bush brackets, rear rails; upper body: roof, pillars,
            // strut towers, arches.
            points: [
                ("FB", 0.0), ("AF", -0.010), ("BB", 0.0), ("SB", 0.0), ("SR", 0.0), ("TB", -0.03), ("RN", 0.0), ("RB", 0.0),
                ("FT", 0.0), ("ST", 0.0), ("BT", 0.0), ("AP", 0.0), ("BP", 0.0), ("CP", 0.0), ("RT", 0.0), ("WA", 0.0),
            ]
            .map(|(n, dy)| (n.to_string(), dy))
            .to_vec(),
            // Outer skin where it stands out past the frame (measured from our mesh,
            // `vehicles::build_driven_cup` on the physics' wheel centres at rest: over
            // 3000 directions the skin vertex furthest past these points and the tyres,
            // taken in turn, the door mirrors' heads left out as they fold): the front
            // wing's top front corner (17.7 cm past before), the bumper's front top
            // (16.1), the rear quarter's top rear corner (14.8), the bumper's lower corner
            // (13.6). Furthest left: 10.1 cm (the bumper's side, low).
            skin: [
                ("FT", [-0.017, -0.135, 0.225]),
                ("FT", [0.192, -0.152, -0.246]),
                ("RT", [-0.001, -0.325, 0.183]),
                ("FB", [0.103, -0.090, -0.082]),
            ]
            .map(|(n, o)| (n.to_string(), o))
            .to_vec(),
            k: 3.0e5,
            c: 3.0e3,
            mu: 0.5,
            v0: 0.05,
            max: 20.0e3,
        },
    }
}

/// The unibody as a coarse equivalent beam frame with its lumped masses, for a trim (body
/// nodes lowered by the trim's shift; the strut tops on their axes; the bushes where the
/// lowered arms put them). The race car's thicker equivalent sections (the cage's
/// stiffness) weigh more than the road car's; that extra steel is taken off the shell's
/// share, so the cage weighs what its own item says.
pub fn frame(trim: Trim) -> FrameDef {
    let mut f = structure(trim);
    // The shell's non-structural share: the body in white less the road car's beam steel;
    // the race car's thicker equivalent sections (the cage's stiffness) are taken off it,
    // so the cage weighs what its own item says.
    let road_steel = structure_mass(&structure(Trim::Road), &frame_params(Trim::Road));
    let extra = structure_mass(&f, &frame_params(trim)) - road_steel;
    let shell = BODY_IN_WHITE - road_steel - extra;
    let rest = remainder();
    for it in MASS_ITEMS {
        let on = match trim {
            Trim::Road => it.road,
            Trim::Cup => it.cup,
        };
        if !on {
            continue;
        }
        for &(node, share) in it.at {
            if node.ends_with("_l") || node.ends_with("_r") {
                f.mass_at(node, it.kg * share, it.label);
            } else {
                f.mass_sym(node, it.kg * share, it.label);
            }
        }
    }
    for (node, share) in [
        ("FB", 0.05), ("FT", 0.06), ("RL", 0.07), ("ST", 0.05), ("BB", 0.08), ("BT", 0.08), ("SB", 0.08), ("SR", 0.07),
        ("TM", 0.06), ("TF", 0.05), ("AP", 0.04), ("BP", 0.05), ("CP", 0.05), ("RT", 0.04), ("RM", 0.04), ("TB", 0.04),
        ("WA", 0.05), ("DT", 0.02), ("RN", 0.02),
    ] {
        f.mass_sym(node, shell * share, "body shell (non-structural share)");
        f.mass_sym(node, rest * share, "remainder to the published kerb mass");
    }
    f
}

/// The frame's nodes, members and panels (no masses).
fn structure(trim: Trim) -> FrameDef {
    use TubeKind::{Main as M, Secondary as S};
    let sh = shift(trim);
    let dy = sh.body;
    let mut f = FrameDef::default();
    f.torsion_nodes = Some(("ST".into(), ["SP".into(), "TB".into()]));
    let n = |f: &mut FrameDef, name: &str, x: f64, y: f64, z: f64| f.node(name, x, y + dy, z);
    // ---- Nodes (right side; mirrored; z = 0 a centre node), road car's height ---------
    n(&mut f, "FB", 1.850, 0.330, 0.480); // front crossmember / bumper mount
    n(&mut f, "FT", 1.800, 0.720, 0.500); // front panel top
    n(&mut f, "RL", 1.223, 0.330, 0.450); // front rail under the strut tower
    let st = strut_top(trim);
    f.node("ST", st.x, st.y, st.z); // strut top mount (camber plate)
    n(&mut f, "AF", 1.330, 0.190, 0.330); // lower arm front pivot (subframe)
    n(&mut f, "AR", 1.000, 0.200, 0.350); // lower arm rear pivot (subframe)
    n(&mut f, "RK", 1.090, 0.250, 0.200); // steering rack mount
    n(&mut f, "EM", 1.250, 0.560, 0.430); // engine / gearbox mount on the rail
    n(&mut f, "BB", 0.780, 0.230, 0.740); // sill front
    n(&mut f, "BT", 0.780, 0.880, 0.660); // scuttle
    n(&mut f, "TF", 0.780, 0.230, 0.0); // floor front centre
    n(&mut f, "SC", 0.780, 0.880, 0.0); // scuttle centre
    n(&mut f, "AP", 0.300, 1.330, 0.620); // A pillar top
    n(&mut f, "RF", 0.300, 1.397, 0.0); // roof front centre
    n(&mut f, "AM", 0.780, 0.620, 0.720); // hinge pillar at the door hinges
    n(&mut f, "SB", -0.250, 0.230, 0.740); // sill at the B pillar
    n(&mut f, "BM", -0.250, 0.880, 0.700); // B pillar at the waist
    n(&mut f, "BP", -0.250, 1.360, 0.640); // B pillar top
    n(&mut f, "RM", -0.250, 1.397, 0.0);
    n(&mut f, "TM", -0.250, 0.230, 0.0); // floor centre under the seats
    n(&mut f, "SR", -0.700, 0.260, 0.720); // sill end, arch front
    n(&mut f, "WU", -0.700, 0.250, 0.0); // rear floor crossmember centre
    let tb = arm_point(trim, BUSH);
    f.node("TB", tb.x, tb.y, tb.z); // twist-beam bush bracket
    n(&mut f, "SP", -1.133, 0.500, 0.560); // rear spring top (side member)
    n(&mut f, "WA", -1.200, 0.720, 0.650); // rear arch top
    n(&mut f, "CP", -1.200, 1.330, 0.620); // C pillar top
    n(&mut f, "RR", -1.200, 1.380, 0.0);
    n(&mut f, "DT", -1.320, 0.620, 0.560); // rear damper top
    n(&mut f, "RN", -1.550, 0.380, 0.520); // rear rail end
    n(&mut f, "RC", -1.550, 0.380, 0.0); // rear crossmember centre
    n(&mut f, "RB", -1.800, 0.400, 0.640); // rear panel bottom
    n(&mut f, "RT", -1.700, 1.250, 0.580); // tailgate header
    n(&mut f, "RE", -1.700, 1.300, 0.0);

    // ---- Members ---------------------------------------------------------------------
    f.tube("FB", "FT", M);
    f.cross("FB", "FB", M);
    f.cross("FT", "FT", S);
    f.tube("FB", "RL", M);
    f.tube("FT", "ST", M);
    f.tube("FT", "EM", M);
    f.tube("RL", "ST", M);
    f.tube("RL", "EM", M);
    f.tube("EM", "ST", M);
    f.tube("RL", "AF", S);
    f.tube("AF", "AR", M);
    f.tube("FB", "AF", S);
    f.cross("AF", "AF", M);
    f.cross("AR", "AR", M);
    f.tube("RL", "AR", S);
    f.tube("RK", "AR", S);
    f.cross("RK", "RK", S);
    f.tube("RL", "BB", M);
    f.tube("AR", "BB", M);
    f.tube("ST", "BT", S);
    f.tube("EM", "BT", S);
    f.tube("BB", "AM", S);
    f.tube("AM", "BT", S);
    f.tube("BT", "SC", S);
    f.tube("BB", "TF", M);
    f.tube("TF", "SC", S);
    f.tube("RK", "BT", S);
    f.tube("BT", "AP", M);
    f.tube("AP", "RF", S);
    f.tube("AP", "BP", S);
    f.tube("BP", "RM", S);
    f.tube("RF", "RM", S);
    f.tube("BP", "CP", S);
    f.tube("CP", "RR", S);
    f.tube("RM", "RR", S);
    f.tube("CP", "RT", S);
    f.tube("RT", "RE", S);
    f.tube("RR", "RE", S);
    f.tube("BB", "SB", M);
    f.tube("SB", "SR", M);
    f.tube("SB", "BM", M);
    f.tube("BM", "BP", M);
    f.tube("TF", "TM", M);
    f.tube("TM", "WU", M);
    f.tube("SB", "TM", M);
    f.tube("SR", "WU", M);
    f.tube("SR", "TB", M);
    f.tube("TB", "WU", S);
    f.tube("SR", "WA", S);
    f.tube("TB", "WA", S);
    f.tube("TB", "SP", M);
    f.tube("SP", "WA", S);
    f.tube("WA", "CP", M);
    f.tube("WA", "DT", S);
    f.tube("SP", "DT", S);
    f.tube("SP", "RN", M);
    f.tube("DT", "RN", S);
    f.tube("DT", "RB", S);
    f.tube("RN", "RB", M);
    f.tube("RN", "RC", M);
    f.tube("RB", "RT", S);
    f.tube("WA", "RT", S);
    f.cross("RB", "RB", M);
    f.cross("WA", "WA", S);
    f.cross("SP", "SP", S);

    // ---- Steel panels (shear) ----------------------------------------------------------
    f.panel(["BB", "SB", "TM", "TF"]); // front floor
    f.panel(["SB", "SR", "WU", "TM"]); // rear floor
    f.panel(["TB", "RN", "RC", "WU"]); // boot floor
    f.panel(["BB", "BT", "SC", "TF"]); // bulkhead
    f.panel(["RL", "ST", "BT", "BB"]); // inner wing / apron
    f.panel(["FB", "FT", "ST", "RL"]); // front apron
    f.panel(["AP", "BP", "RM", "RF"]); // roof front
    f.panel(["BP", "CP", "RR", "RM"]); // roof middle
    f.panel(["CP", "RT", "RE", "RR"]); // roof rear
    f.panel(["SR", "WA", "CP", "BP"]); // rear quarter
    f.panel(["TB", "SP", "WA", "SR"]); // rear arch
    f.panel(["RN", "RB", "RT", "DT"]); // rear corner

    f
}
