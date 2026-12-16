//! Registry of live-tunable setup quantities: dotted name, unit, range, description, and a
//! getter/setter on `CarParams`. Angles are degrees and gaps millimetres at this interface
//! whatever the struct stores. Used by the control channel (`control`).

use m7_physics::CarParams;
use std::sync::OnceLock;

/// Drawer tab / grouping of the tunables.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    TyresFront,
    TyresRear,
    Springs,
    RollAlignment,
    Differential,
    Brakes,
    AeroSteering,
    Driveline,
    Frame,
}

impl Group {
    pub const ALL: [Group; 9] = [
        Group::TyresFront,
        Group::TyresRear,
        Group::Springs,
        Group::RollAlignment,
        Group::Differential,
        Group::Brakes,
        Group::AeroSteering,
        Group::Driveline,
        Group::Frame,
    ];

    /// Stable key (MCP output, `--drawer` option).
    pub fn key(self) -> &'static str {
        match self {
            Group::TyresFront => "tyres_front",
            Group::TyresRear => "tyres_rear",
            Group::Springs => "springs_dampers",
            Group::RollAlignment => "roll_alignment",
            Group::Differential => "differential",
            Group::Brakes => "brakes",
            Group::AeroSteering => "aero_steering",
            Group::Driveline => "driveline",
            Group::Frame => "frame",
        }
    }

    /// Short tab title.
    pub fn title(self) -> &'static str {
        match self {
            Group::TyresFront => "Tyres F",
            Group::TyresRear => "Tyres R",
            Group::Springs => "Springs & dampers",
            Group::RollAlignment => "Roll & alignment",
            Group::Differential => "Differential",
            Group::Brakes => "Brakes",
            Group::AeroSteering => "Aero & steering",
            Group::Driveline => "Driveline",
            Group::Frame => "Frame",
        }
    }
}

pub struct Tunable {
    pub name: &'static str,
    /// Short human label (drawer row).
    pub label: &'static str,
    pub group: Group,
    /// Changing it rebuilds the car model in the physics (~100 ms hitch).
    pub rebuild: bool,
    pub unit: &'static str,
    pub min: f64,
    pub max: f64,
    pub desc: &'static str,
    pub get: fn(&CarParams) -> f64,
    pub set: fn(&mut CarParams, f64),
}

/// A gear ratio: reads 0 and ignores writes for a gear the car does not have.
macro_rules! gear {
    ($label:expr, $name:expr, $min:expr, $max:expr, $desc:expr, $i:expr) => {
        Tunable {
            name: $name,
            label: $label,
            group: Group::Driveline,
            rebuild: false,
            unit: "-",
            min: $min,
            max: $max,
            desc: $desc,
            get: |p: &CarParams| p.driveline.ratios.get($i).copied().unwrap_or(0.0),
            set: |p: &mut CarParams, v: f64| {
                if let Some(r) = p.driveline.ratios.get_mut($i) {
                    *r = v;
                }
            },
        }
    };
}

/// Entry for a plain f64 field stored in the interface unit.
macro_rules! f {
    ($group:expr, $label:expr, $name:expr, $unit:expr, $min:expr, $max:expr, $desc:expr, $p:ident => $field:expr) => {
        Tunable {
            name: $name,
            label: $label,
            group: $group,
            rebuild: false,
            unit: $unit,
            min: $min,
            max: $max,
            desc: $desc,
            get: |$p: &CarParams| $field,
            set: |$p: &mut CarParams, v: f64| $field = v,
        }
    };
}

/// Entry for a field scaled by `$k` at the interface (interface = stored × k).
macro_rules! scaled {
    ($group:expr, $label:expr, $name:expr, $unit:expr, $min:expr, $max:expr, $desc:expr, $k:expr, $p:ident => $field:expr) => {
        Tunable {
            name: $name,
            label: $label,
            group: $group,
            rebuild: false,
            unit: $unit,
            min: $min,
            max: $max,
            desc: $desc,
            get: |$p: &CarParams| $field * $k,
            set: |$p: &mut CarParams, v: f64| $field = v / $k,
        }
    };
}

/// The same tyre field for both axles.
macro_rules! tyre {
    ($out:ident, $label:literal, $short:literal, $unit:expr, $min:expr, $max:expr, $desc:expr, $field:ident) => {
        $out.push(f!(Group::TyresFront, $label, concat!("tyre.front.", $short), $unit, $min, $max, $desc, p => p.tyre_front.$field));
        $out.push(f!(Group::TyresRear, $label, concat!("tyre.rear.", $short), $unit, $min, $max, $desc, p => p.tyre_rear.$field));
    };
}

/// Spring/damper fields for both ends.
macro_rules! coil {
    ($out:ident, rebuild, $($rest:tt)*) => {
        let n = $out.len();
        coil!($out, $($rest)*);
        for t in &mut $out[n..] {
            t.rebuild = true;
        }
    };
    ($out:ident, $group:expr, $label:literal, $short:literal, $unit:expr, $min:expr, $max:expr, $desc:expr, $field:ident) => {
        $out.push(f!($group, concat!("Front ", $label), concat!("front.", $short), $unit, $min, $max, $desc, p => p.front_coilover.$field));
        $out.push(f!($group, concat!("Rear ", $label), concat!("rear.", $short), $unit, $min, $max, $desc, p => p.rear_coilover.$field));
    };
    ($out:ident, $group:expr, $label:literal, $short:literal, $unit:expr, $min:expr, $max:expr, $desc:expr, $field:ident, $k:expr) => {
        $out.push(scaled!($group, concat!("Front ", $label), concat!("front.", $short), $unit, $min, $max, $desc, $k, p => p.front_coilover.$field));
        $out.push(scaled!($group, concat!("Rear ", $label), concat!("rear.", $short), $unit, $min, $max, $desc, $k, p => p.rear_coilover.$field));
    };
}

/// Mark an entry as rebuilding the car model when changed.
fn rb(mut t: Tunable) -> Tunable {
    t.rebuild = true;
    t
}

fn build() -> Vec<Tunable> {
    let mut v = Vec::new();

    // ---- Tyres (Pacejka-style, per axle) ----------------------------------------------
    tyre!(
        v,
        "Lateral grip (mu y)",
        "grip_lat",
        "-",
        0.8,
        2.2,
        "Peak lateral friction coefficient at nominal load (muy). Main grip level of the axle.",
        muy
    );
    tyre!(
        v,
        "Longitudinal grip (mu x)",
        "grip_long",
        "-",
        0.8,
        2.2,
        "Peak longitudinal friction coefficient at nominal load (mux): traction and braking grip.",
        mux
    );
    tyre!(v, "Load sensitivity, lat", "load_sens_lat", "-", -0.5, 0.1, "Change of lateral friction per unit load above nominal (negative: grip falls with load, so load transfer costs grip).", muy_load);
    tyre!(
        v,
        "Load sensitivity, long",
        "load_sens_long",
        "-",
        -0.5,
        0.1,
        "Change of longitudinal friction per unit load above nominal.",
        mux_load
    );
    tyre!(
        v,
        "Nominal load",
        "nominal_load",
        "N",
        800.0,
        3500.0,
        "Nominal (reference) tyre load for the friction and stiffness laws.",
        fz0
    );
    tyre!(v, "Cornering stiffness", "cornering_stiffness", "1/rad", 5.0, 60.0, "Peak cornering stiffness / nominal load (pKy1). Higher = sharper response, peak at smaller slip angle.", ky1);
    tyre!(
        v,
        "Cornering stiffness peak load",
        "cornering_stiffness_load",
        "-",
        0.5,
        4.0,
        "Load (as multiple of nominal) at which cornering stiffness peaks (pKy2).",
        ky2
    );
    tyre!(v, "Slip stiffness", "slip_stiffness", "-", 5.0, 60.0, "Longitudinal slip stiffness / load (pKx1). Higher = traction peaks at a smaller slip ratio.", kx);
    tyre!(
        v,
        "Slip stiffness load exp.",
        "slip_stiffness_load",
        "-",
        -1.0,
        1.0,
        "Exponential load dependence of the slip stiffness (pKx3).",
        kx_load
    );
    tyre!(
        v,
        "Shape C, lat",
        "shape_lat",
        "-",
        1.0,
        2.0,
        "Lateral Magic Formula shape factor C: larger = sharper peak and more drop-off past it.",
        cy
    );
    tyre!(
        v,
        "Shape C, long",
        "shape_long",
        "-",
        1.0,
        2.0,
        "Longitudinal shape factor C: larger = sharper peak and more drop-off past it.",
        cx
    );
    tyre!(v, "Fall-off E, lat", "falloff_lat", "-", -3.0, 0.9, "Lateral curvature factor E (sliding fall-off): lower/negative = force holds up after the peak, higher = falls away (snappier).", ey);
    tyre!(
        v,
        "Fall-off E, long",
        "falloff_long",
        "-",
        -3.0,
        0.9,
        "Longitudinal curvature factor E (sliding fall-off after the traction peak).",
        ex
    );
    tyre!(
        v,
        "Camber thrust",
        "camber_thrust",
        "-",
        0.0,
        2.0,
        "Camber thrust per radian of camber, as a fraction of load.",
        camber_thrust
    );
    tyre!(
        v,
        "Camber grip loss",
        "camber_grip_loss",
        "-",
        0.0,
        10.0,
        "Reduction of lateral friction with camber squared (pDy3).",
        muy_camber
    );
    tyre!(v, "Combined rBx1", "combined_rbx1", "-", 2.0, 40.0, "Combined slip: how fast longitudinal force falls with slip angle (rBx1). Higher = less traction while cornering.", rbx1);
    tyre!(
        v,
        "Combined rBx2",
        "combined_rbx2",
        "-",
        2.0,
        40.0,
        "Combined slip: slip-ratio dependence of the above (rBx2).",
        rbx2
    );
    tyre!(
        v,
        "Combined rCx1",
        "combined_rcx1",
        "-",
        0.5,
        2.0,
        "Combined slip shape for longitudinal force (rCx1).",
        rcx1
    );
    tyre!(v, "Combined rBy1", "combined_rby1", "-", 2.0, 40.0, "Combined slip: how fast lateral force falls with slip ratio (rBy1). Higher = wheelspin/locking kills more side grip.", rby1);
    tyre!(
        v,
        "Combined rBy2",
        "combined_rby2",
        "-",
        2.0,
        40.0,
        "Combined slip: slip-angle dependence of the above (rBy2).",
        rby2
    );
    tyre!(
        v,
        "Combined rCy1",
        "combined_rcy1",
        "-",
        0.5,
        2.0,
        "Combined slip shape for lateral force (rCy1).",
        rcy1
    );
    tyre!(
        v,
        "Carcass stiffness, long",
        "relax_stiffness_long",
        "N/m",
        50e3,
        1.5e6,
        "Carcass longitudinal stiffness (relaxation length = slip stiffness / this).",
        carcass_kx
    );
    tyre!(
        v,
        "Carcass stiffness, lat",
        "relax_stiffness_lat",
        "N/m",
        20e3,
        600e3,
        "Carcass lateral stiffness: lower = longer relaxation length, lazier response to steering.",
        carcass_ky
    );
    tyre!(
        v,
        "Carcass damping, long",
        "relax_damping_long",
        "N s/m",
        100.0,
        8000.0,
        "Carcass longitudinal damping.",
        carcass_dx
    );
    tyre!(
        v,
        "Carcass damping, lat",
        "relax_damping_lat",
        "N s/m",
        100.0,
        8000.0,
        "Carcass lateral damping.",
        carcass_dy
    );
    tyre!(
        v,
        "Radial stiffness",
        "radial_stiffness",
        "N/m",
        100e3,
        500e3,
        "Vertical tyre stiffness (pressure proxy).",
        k_radial
    );
    tyre!(
        v,
        "Radial damping",
        "radial_damping",
        "N s/m",
        50.0,
        2000.0,
        "Vertical tyre damping.",
        c_radial
    );
    tyre!(
        v,
        "Pneumatic trail",
        "trail",
        "m",
        0.0,
        0.08,
        "Pneumatic trail at zero slip (steering feel / aligning torque).",
        trail0
    );
    tyre!(
        v,
        "Trail decay",
        "trail_decay",
        "-",
        1.0,
        30.0,
        "Decay of pneumatic trail with slip angle.",
        trail_b
    );
    tyre!(
        v,
        "Rolling resistance",
        "rolling_resistance",
        "-",
        0.0,
        0.05,
        "Rolling-resistance coefficient.",
        rolling_resistance
    );

    // ---- Springs, dampers, stops (front double wishbone, rear de Dion) -----------------
    coil!(v, rebuild, Group::Springs, "spring rate", "spring_rate", "N/m", 8e3, 90e3, "Coil-over spring rate (at the unit, not the wheel). Stiffer end = more load transfer there in roll.", rate);
    coil!(
        v,
        Group::Springs,
        "bump damping",
        "bump_damping",
        "N s/m",
        300.0,
        10e3,
        "Damper compression coefficient. More = faster weight transfer onto that end.",
        bump_damping
    );
    coil!(v, Group::Springs, "rebound damping", "rebound_damping", "N s/m", 300.0, 15e3, "Damper extension coefficient. More = slower unloading of that end (e.g. rear on lift-off).", rebound_damping);
    coil!(
        v,
        Group::Springs,
        "bump-stop gap",
        "bump_gap",
        "mm",
        5.0,
        100.0,
        "Travel from design ride height to the bump rubber.",
        bump_gap,
        1000.0
    );
    coil!(
        v,
        Group::Springs,
        "bump-stop rate",
        "bump_rate",
        "N/m",
        20e3,
        600e3,
        "Bump-rubber rate (progressive).",
        bump_rate
    );
    coil!(
        v,
        Group::Springs,
        "droop-stop gap",
        "droop_gap",
        "mm",
        5.0,
        150.0,
        "Extension from design ride height to the droop stop (limits inner-wheel lift).",
        droop_gap,
        1000.0
    );
    coil!(
        v,
        Group::Springs,
        "droop-stop rate",
        "droop_rate",
        "N/m",
        20e3,
        1e6,
        "Droop-stop rate.",
        droop_rate
    );

    coil!(v, rebuild, Group::RollAlignment, "perch offset", "perch_offset", "mm", -30.0, 30.0, "Spring perch adjustment at both corners of that end (positive raises that end: ride height / rake). Geometry change: brief hitch.", perch_offset, 1000.0);

    v.push(f!(Group::RollAlignment, "Front anti-roll bar", "front.arb_rate", "N/m", 0.0, 80e3,
        "Front anti-roll bar, force per metre of left/right wheel travel difference. More = more front roll stiffness share = more understeer.",
        p => p.front_arb));

    // ---- Alignment -----------------------------------------------------------------
    v.push(rb(f!(Group::RollAlignment, "Front camber", "front.camber_deg", "deg", -4.0, 1.0, "Front static camber (negative = top inboard). Changes geometry: brief hitch while the car re-settles.", p => p.front.static_camber_deg)));
    v.push(rb(f!(Group::RollAlignment, "Front toe-in", "front.toe_in_deg", "deg", -1.0, 1.0, "Front static toe-in per wheel (negative = toe-out: sharper turn-in, less stable). Geometry change.", p => p.front.static_toe_in_deg)));
    v.push(rb(f!(Group::RollAlignment, "Front caster adjust", "front.caster_adjust_deg", "deg", -3.0, 3.0, "Caster added to the base geometry (upper ball joint shimmed fore/aft). More = more self-centring and camber gain with steer. Geometry change.", p => p.front.caster_adjust_deg)));
    v.push(rb(f!(Group::RollAlignment, "Rear camber", "rear.camber_deg", "deg", -4.0, 1.0, "Rear static camber. Geometry change.", p => p.rear.static_camber_deg)));
    v.push(rb(f!(Group::RollAlignment, "Rear toe-in", "rear.toe_in_deg", "deg", -1.0, 1.5, "Rear static toe-in per wheel (more = more stable). Geometry change.", p => p.rear.static_toe_in_deg)));

    // ---- Chassis -----------------------------------------------------------------------
    v.push(rb(f!(Group::RollAlignment, "Cross weight", "chassis.cross_weight", "-", 0.45, 0.55, "Static cross weight (FL+RR)/total set by the spring perches. >0.5 = more understeer turning left / oversteer turning right.", p => p.cross_weight)));

    // ---- Differential ----------------------------------------------------------------
    v.push(f!(Group::Differential, "LSD preload", "lsd.preload", "Nm", 0.0, 400.0, "Limited-slip preload: locking torque always present. More = less inside-wheel spin, more push on turn-in.", p => p.driveline.lsd_preload));
    v.push(f!(Group::Differential, "LSD ramp, drive", "lsd.ramp_drive", "-", 0.0, 1.5, "Locking torque per unit input torque on power. More = better traction out of corners, more power oversteer once it lets go.", p => p.driveline.lsd_ramp));
    v.push(f!(Group::Differential, "LSD ramp, coast", "lsd.ramp_coast", "-", 0.0, 1.5, "Locking per unit torque on the overrun (lift-off / engine braking). More = more stable on lift but more entry understeer.", p => p.driveline.lsd_ramp_coast));

    // ---- Brakes ------------------------------------------------------------------------
    v.push(Tunable {
        name: "brakes.bias",
        label: "Brake bias (front)",
        group: Group::Brakes,
        rebuild: false,
        unit: "-",
        min: 0.40,
        max: 0.85,
        desc: "Front share of brake torque (total kept). Lower = rears lock earlier, car rotates under braking.",
        get: |p| p.brakes.front_max / (p.brakes.front_max + p.brakes.rear_max),
        set: |p, v| {
            let s = p.brakes.front_max + p.brakes.rear_max;
            p.brakes.front_max = v * s;
            p.brakes.rear_max = (1.0 - v) * s;
        },
    });
    v.push(Tunable {
        name: "brakes.max_torque",
        label: "Total brake torque",
        group: Group::Brakes,
        rebuild: false,
        unit: "Nm",
        min: 1500.0,
        max: 8000.0,
        desc: "Total brake torque of all four wheels at full pedal (bias kept).",
        get: |p| 2.0 * (p.brakes.front_max + p.brakes.rear_max),
        set: |p, v| {
            let s = p.brakes.front_max + p.brakes.rear_max;
            let k = v / (2.0 * s);
            p.brakes.front_max *= k;
            p.brakes.rear_max *= k;
        },
    });
    v.push(f!(Group::Brakes, "Handbrake torque", "brakes.handbrake", "Nm", 0.0, 2500.0, "Handbrake torque per rear wheel at full lever.", p => p.brakes.handbrake_max));

    // ---- Aero --------------------------------------------------------------------------
    v.push(f!(Group::AeroSteering, "Drag area CdA", "aero.cda", "m^2", 0.4, 1.5, "Drag area Cd*A.", p => p.aero.cda));
    v.push(f!(Group::AeroSteering, "Front lift ClA", "aero.cla_front", "m^2", -1.5, 0.5, "Front lift area Cl*A (positive = lift, negative = downforce).", p => p.aero.cla_front));
    v.push(f!(Group::AeroSteering, "Rear lift ClA", "aero.cla_rear", "m^2", -1.5, 0.5, "Rear lift area Cl*A (positive = lift, negative = downforce).", p => p.aero.cla_rear));

    // ---- Steering ----------------------------------------------------------------------
    v.push(scaled!(Group::AeroSteering, "Rack travel (ratio)", "steering.rack_travel", "mm", 20.0, 90.0,
        "Rack travel at full steering input (steering ratio / lock). More = quicker steering and more lock.",
        1000.0, p => p.steering.rack_travel));
    v.push(f!(Group::AeroSteering, "Steering lag", "steering.lag", "s", 0.005, 0.15, "Driver hands/column lag between commanded and actual rack position.", p => p.steering.tau));

    // ---- Driveline ---------------------------------------------------------------------
    v.push(f!(Group::Driveline, "Final drive", "driveline.final_drive", "-", 2.5, 5.5, "Final-drive ratio. Higher = more wheel torque, more wheelspin, lower top speed per gear.", p => p.driveline.final_drive));
    v.push(gear!("1st gear", "driveline.ratio_1", 1.5, 4.5, "1st gear ratio.", 0));
    v.push(gear!("2nd gear", "driveline.ratio_2", 1.0, 3.0, "2nd gear ratio.", 1));
    v.push(gear!("3rd gear", "driveline.ratio_3", 0.8, 2.2, "3rd gear ratio.", 2));
    v.push(gear!("4th gear", "driveline.ratio_4", 0.6, 1.6, "4th gear ratio.", 3));
    v.push(gear!("5th gear", "driveline.ratio_5", 0.5, 1.3, "5th gear ratio.", 4));
    v.push(f!(Group::Driveline, "Launch bite rpm", "driveline.launch_bite_rpm", "rpm", 800.0, 4000.0, "Auto-clutch launch: engine speed where the clutch starts to bite.", p => p.driveline.launch_bite_rpm));
    v.push(f!(Group::Driveline, "Launch full rpm", "driveline.launch_full_rpm", "rpm", 1500.0, 7000.0, "Auto-clutch launch: engine speed at full clutch capacity (must exceed bite rpm). Lower = gentler launches.", p => p.driveline.launch_full_rpm));
    v.push(f!(Group::Driveline, "Clutch capacity", "driveline.clutch_capacity", "Nm", 150.0, 800.0, "Clutch torque capacity.", p => p.driveline.clutch_capacity));
    v.push(f!(Group::Driveline, "Upshift neutral time", "driveline.upshift_cut", "s", 0.0, 0.6, "Time the lever spends in neutral on an upshift (fuel cut). Longer = engine revs fall further before the clutch bites, gentler shift, slower 0-100.", p => p.driveline.upshift_cut));
    v.push(f!(Group::Driveline, "Clutch release time", "driveline.engage_time", "s", 0.02, 0.8, "How long the driver takes to let the clutch out after a shift. Shorter = harsher torque spike at the rears.", p => p.driveline.engage_time));
    v.push(f!(Group::Driveline, "Upshift sync cut", "driveline.upshift_sync_cut", "s", 0.0, 1.0, "Upshifts: keep the fuel cut until the clutch has pulled the engine down to the new gear's speed, for at most this long. 0 = flat shift (fuel back as soon as the gear is in).", p => p.driveline.upshift_sync_cut));

    // ---- Frame -------------------------------------------------------------------------
    v.push(rb(f!(Group::Frame, "Modal damping", "frame.modal_damping", "-", 0.005, 0.2, "Modal damping ratio of the frame flex modes.", p => p.modal_damping)));
    v.push(Tunable {
        name: "frame.n_flex",
        label: "Flex modes",
        group: Group::Frame,
        rebuild: true,
        unit: "modes",
        min: 0.0,
        max: m7_physics::chassis::MAX_FLEX as f64,
        desc: "Number of retained elastic frame modes (0 = rigid chassis). Integer. Rebuilds the frame model: brief hitch.",
        get: |p| p.n_flex as f64,
        set: |p, v| p.n_flex = v.round() as usize,
    });
    v.push(rb(f!(Group::Frame, "Flex mode cap", "frame.flex_cap_hz", "Hz", 30.0, 400.0, "Highest frame-mode frequency retained.", p => p.flex_cap_hz)));

    v
}

/// The pressure of a city car tyre [bar], from its radial rate (proportional to it).
fn city_pressure(t: &m7_physics::tyre::TyreParams) -> f64 {
    t.k_radial / m7_physics::cars::city_car::k_radial(1.0)
}

/// Which set a city car tyre is of (the carcass' fore-aft rate tells them apart; no
/// tunable changes it).
fn city_set_of(t: &m7_physics::tyre::TyreParams) -> CityTyres {
    let cross = CityTyres::CrossPly.tyres().0.carcass_kx;
    if (t.carcass_kx - cross).abs() < 1e-6 * cross {
        CityTyres::CrossPly
    } else {
        CityTyres::Radial
    }
}

/// The city car's tyre sets (`m7_physics::cars::city_car::TyreSet`): a fitted part like
/// the engine, chosen in the drawer and kept in a setup as `"tyres"`.
pub use m7_physics::cars::city_car::TyreSet as CityTyres;

/// Whether a tunable is a tyre's inflation pressure (the tyre's stiffnesses follow it).
pub fn is_pressure(t: &Tunable) -> bool {
    t.unit == "bar"
}

/// A tyre set's name in a setup file and on the control channel.
pub fn city_tyres_key(set: CityTyres) -> &'static str {
    match set {
        CityTyres::Radial => "radial",
        CityTyres::CrossPly => "cross-ply",
    }
}

pub fn city_tyres_by_key(key: &str) -> Option<CityTyres> {
    CityTyres::ALL.into_iter().find(|s| city_tyres_key(*s) == key.trim())
}

/// The tyre set on these parameters (None: not the city car, which alone has a choice).
pub fn city_tyres(p: &CarParams) -> Option<CityTyres> {
    is_city(p).then(|| city_set_of(&p.tyre_front))
}

/// Fit a tyre set to the city car: every tyre setting of both axles goes to that set's own
/// values at the present pressures. Nothing on another car.
pub fn fit_city_tyres(p: &mut CarParams, set: CityTyres) {
    if is_city(p) {
        let (f, r) = set.tyres_at(city_pressure(&p.tyre_front), city_pressure(&p.tyre_rear));
        p.tyre_front = f;
        p.tyre_rear = r;
    }
}

/// The city car's own tunables: its tyre pressures (its tyre model takes the inflation
/// pressure, `m7_physics::cars::city_car`; the other cars' tyres have none). They read 0
/// and ignore writes on another car.
fn build_city() -> Vec<Tunable> {
    use m7_physics::cars::city_car as cc;
    use m7_physics::tyre::TyreParams;
    /// Inflate to `bar`: everything the pressure sets in the tyre's model (radial rate,
    /// cornering stiffness and the carcass' side rate, rolling resistance) follows by its
    /// own law; the other tyre settings stay as they are.
    fn inflate(t: &mut TyreParams, bar: f64) {
        let old = city_pressure(t);
        if old <= 0.0 || bar <= 0.0 {
            return;
        }
        let exponent = match city_set_of(t) {
            cc::TyreSet::Radial => 0.4,
            cc::TyreSet::CrossPly => 0.5,
        };
        let k = cc::cornering_pressure_factor(bar, exponent) / cc::cornering_pressure_factor(old, exponent);
        t.k_radial = cc::k_radial(bar);
        t.ky1 *= k;
        t.carcass_ky *= k;
        t.rolling_resistance *= cc::rolling_resistance_at(1.0, bar) / cc::rolling_resistance_at(1.0, old);
    }
    let pressure_desc = "Inflation pressure. Lower: a softer tyre (lower radial rate, the car sits lower on it), less cornering stiffness, so that axle runs at a bigger slip angle, and more rolling resistance; peak grip is taken as unchanged. The factory's 1.2 front / 1.6 rear makes the lighter front end slip first; equal pressures or a soft rear let the tail, with the engine behind it, come round.";
    vec![
        Tunable {
            name: "tyre.front.pressure",
            label: "Pressure",
            group: Group::TyresFront,
            rebuild: false,
            unit: "bar",
            min: 0.8,
            max: 2.4,
            desc: pressure_desc,
            get: |p| if is_city(p) { city_pressure(&p.tyre_front) } else if is_cup(p) { cup_pressure(&p.tyre_front) } else { 0.0 },
            set: |p, v| {
                if is_city(p) {
                    inflate(&mut p.tyre_front, v)
                } else if is_cup(p) {
                    inflate_cup(&mut p.tyre_front, v)
                }
            },
        },
        Tunable {
            name: "tyre.rear.pressure",
            label: "Pressure",
            group: Group::TyresRear,
            rebuild: false,
            unit: "bar",
            min: 0.8,
            max: 2.4,
            desc: pressure_desc,
            get: |p| if is_city(p) { city_pressure(&p.tyre_rear) } else if is_cup(p) { cup_pressure(&p.tyre_rear) } else { 0.0 },
            set: |p, v| {
                if is_city(p) {
                    inflate(&mut p.tyre_rear, v)
                } else if is_cup(p) {
                    inflate_cup(&mut p.tyre_rear, v)
                }
            },
        },
    ]
}

/// Whether these are the city car's parameters (its engine).
fn is_city(p: &CarParams) -> bool {
    p.engine.id == "0.5"
}

/// Whether these are the cup hatchback's parameters (one of its engines: cup, free
/// intake, or the road car's).
pub fn is_cup(p: &CarParams) -> bool {
    matches!(p.engine.id, "1.6c" | "1.6f" | "1.6r")
}

/// The cup hatchback's tyre sets (`m7_physics::cars::cup_hatchback::TyreSet`): a fitted
/// part, chosen in the drawer (and saved with the car's options) and kept in a setup as
/// `"tyres"`.
pub use m7_physics::cars::cup_hatchback::TyreSet as CupTyres;

/// Which set a cup hatchback tyre is of (their radii differ; no tunable changes it).
fn cup_set_of(t: &m7_physics::tyre::TyreParams) -> CupTyres {
    use m7_physics::cars::cup_hatchback as ch;
    if (t.radius - ch::ROAD_RADIUS).abs() < 1e-6 {
        CupTyres::Road
    } else {
        CupTyres::Slick
    }
}

/// The pressure of a cup hatchback tyre [bar], from its radial rate (`slick_k_radial`,
/// `k_radial`: the inverse of each set's law).
fn cup_pressure(t: &m7_physics::tyre::TyreParams) -> f64 {
    use m7_physics::cars::cup_hatchback as ch;
    match cup_set_of(t) {
        // (Both laws are straight lines in the pressure: read back from two points.)
        CupTyres::Slick => {
            let k0 = ch::slick_k_radial(0.0);
            (t.k_radial - k0) / (ch::slick_k_radial(1.0) - k0)
        }
        CupTyres::Road => t.k_radial / ch::k_radial(1.0, ch::ROAD_WIDTH, ch::ROAD_RADIUS),
    }
}

/// Inflate a cup hatchback tyre to `bar`: what the pressure sets in its model (radial rate,
/// cornering stiffness and the carcass' side rate, rolling resistance) follows by the set's
/// own laws (`m7_physics::cars::cup_hatchback::slick_tyre`, `road_tyre`); the other tyre
/// settings stay as they are.
fn inflate_cup(t: &mut m7_physics::tyre::TyreParams, bar: f64) {
    use m7_physics::cars::cup_hatchback as ch;
    let old = cup_pressure(t);
    if old <= 0.0 || bar <= 0.0 {
        return;
    }
    let (k, exponent) = match cup_set_of(t) {
        CupTyres::Slick => (ch::slick_k_radial(bar), 0.3),
        CupTyres::Road => (ch::k_radial(bar, ch::ROAD_WIDTH, ch::ROAD_RADIUS), 0.4),
    };
    let f = ch::pressure_factor(bar, old, exponent);
    t.k_radial = k;
    t.ky1 *= f;
    t.carcass_ky *= f;
    t.rolling_resistance *= ch::pressure_factor(bar, old, -0.4);
}

/// The tyre set on these parameters (None: not the cup hatchback).
pub fn cup_tyres(p: &CarParams) -> Option<CupTyres> {
    is_cup(p).then(|| cup_set_of(&p.tyre_front))
}

/// Fit a tyre set to the cup hatchback: every tyre setting of both axles goes to that
/// set's own values at its usual pressures (a slick and a road tyre run at different
/// ones), the rims' bottoming with the tyre's section. Nothing on another car, nor when
/// the set is already on.
pub fn fit_cup_tyres(p: &mut CarParams, set: CupTyres) {
    use m7_physics::cars::cup_hatchback as ch;
    if !is_cup(p) || cup_set_of(&p.tyre_front) == set {
        return;
    }
    let (f, r) = set.tyres();
    let rim = ch::params_with(ch::Trim::Cup, set, ch::SLICK_PRESSURE, ch::SLICK_PRESSURE).rim;
    p.tyre_front = f;
    p.tyre_rear = r;
    p.rim = rim;
}

/// A cup hatchback tyre set's name in a setup file, `car.json` and on the control channel.
pub fn cup_tyres_key(set: CupTyres) -> &'static str {
    match set {
        CupTyres::Slick => "slick",
        CupTyres::Road => "road",
    }
}

pub fn cup_tyres_by_key(key: &str) -> Option<CupTyres> {
    CupTyres::ALL.into_iter().find(|s| cup_tyres_key(*s) == key.trim())
}

/// A tyre set of a car that has a choice (the city car's or the cup hatchback's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TyreChoice {
    City(CityTyres),
    Cup(CupTyres),
}

impl TyreChoice {
    pub fn key(self) -> &'static str {
        match self {
            TyreChoice::City(s) => city_tyres_key(s),
            TyreChoice::Cup(s) => cup_tyres_key(s),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            TyreChoice::City(s) => s.name(),
            TyreChoice::Cup(s) => s.name(),
        }
    }
}

/// The tyre set on these parameters (None: a car with one set).
pub fn tyres_of(p: &CarParams) -> Option<TyreChoice> {
    city_tyres(p)
        .map(TyreChoice::City)
        .or_else(|| cup_tyres(p).map(TyreChoice::Cup))
}

/// The sets the car with these parameters can wear (empty: one set).
pub fn tyre_choices(p: &CarParams) -> Vec<TyreChoice> {
    if is_city(p) {
        CityTyres::ALL.map(TyreChoice::City).to_vec()
    } else if is_cup(p) {
        CupTyres::ALL.map(TyreChoice::Cup).to_vec()
    } else {
        Vec::new()
    }
}

/// One of the car's sets by key.
pub fn tyres_by_key(p: &CarParams, key: &str) -> Option<TyreChoice> {
    if is_city(p) {
        city_tyres_by_key(key).map(TyreChoice::City)
    } else if is_cup(p) {
        cup_tyres_by_key(key).map(TyreChoice::Cup)
    } else {
        None
    }
}

/// Fit a set (nothing if it is not this car's).
pub fn fit_tyres(p: &mut CarParams, set: TyreChoice) {
    match set {
        TyreChoice::City(s) => fit_city_tyres(p, s),
        TyreChoice::Cup(s) => fit_cup_tyres(p, s),
    }
}

/// The diameter [mm] of the cup hatchback's twist beam's welded-in anti-roll bar, read
/// back from the beam's torsion rate (`m7_physics::cars::cup_hatchback::bar_rate`: a solid
/// bar the beam's length; 0: none, the plain beam).
fn cup_bar_mm(p: &CarParams) -> f64 {
    use m7_physics::cars::cup_hatchback as ch;
    use m7_physics::params::Suspension;
    match &p.rear.suspension {
        Suspension::TwistBeam(t) if is_cup(p) => {
            let extra = (t.torsion_rate - ch::beam_torsion_rate()).max(0.0);
            1000.0 * (extra / ch::bar_rate(1.0, ch::BEAM_LENGTH)).powf(0.25)
        }
        _ => 0.0,
    }
}

fn set_cup_bar_mm(p: &mut CarParams, mm: f64) {
    use m7_physics::cars::cup_hatchback as ch;
    use m7_physics::params::Suspension;
    if !is_cup(p) {
        return;
    }
    if let Suspension::TwistBeam(t) = &mut p.rear.suspension {
        t.torsion_rate = ch::beam_torsion_rate() + ch::bar_rate(mm.max(0.0) / 1000.0, ch::BEAM_LENGTH);
    }
}

/// The cup hatchback's own tunables beyond the pressures: the bar inside its twist beam.
/// It reads 0 and ignores writes on another car.
fn build_cup() -> Vec<Tunable> {
    vec![Tunable {
        name: "rear.beam_bar_mm",
        label: "Rear bar in the beam",
        group: Group::RollAlignment,
        rebuild: true,
        unit: "mm",
        min: 0.0,
        max: 32.0,
        desc: "Diameter of the solid anti-roll bar welded inside the rear twist beam (0: the plain beam). The beam's own torsion is already a rear anti-roll bar; the bar adds to it as the fourth power of its diameter (the default bar about quadruples it). More: less rear grip, more turn-in and lift-off rotation, the inside rear wheel goes light sooner. Geometry change: brief hitch.",
        get: cup_bar_mm,
        set: set_cup_bar_mm,
    }]
}

/// Every tunable: the common ones (`registry`), then the ones only one car has.
pub fn all() -> &'static [Tunable] {
    &tables().0
}

fn tables() -> &'static (Vec<Tunable>, usize) {
    static ALL: OnceLock<(Vec<Tunable>, usize)> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut v = build();
        let n = v.len();
        v.extend(build_city());
        v.extend(build_cup());
        (v, n)
    })
}

/// The tunables every car is described with (the roadster has them all); `all` adds those
/// only one car has.
pub fn registry() -> &'static [Tunable] {
    let (v, n) = tables();
    &v[..*n]
}

pub fn find(name: &str) -> Option<&'static Tunable> {
    all().iter().find(|t| t.name == name)
}

/// Whether a tunable exists on the car with these parameters: the limited-slip settings
/// only with a limited-slip differential, the caster adjustment only on a double-wishbone
/// front (shimmed upper ball joint), a spring rate only where the axle has coil springs
/// (a leaf-sprung axle's rate is in the leaf), a gear only if the gearbox has it, the
/// timings of a synchromesh change only with synchromesh, tyre pressures only on the city
/// car and the cup hatchback (whose radial rates are the pressure's), the bar in the
/// twist beam on the cup hatchback. The others are on every car.
pub fn applies(t: &Tunable, p: &CarParams) -> bool {
    use m7_physics::driveline::DiffKind;
    use m7_physics::params::Suspension;
    let lsd = |p: &CarParams| {
        p.drive.drive.diff == DiffKind::ClutchLsd
            || p.drive
                .transfer
                .as_ref()
                .is_some_and(|t| t.drive.diff == DiffKind::ClutchLsd)
    };
    match t.name {
        n if n.starts_with("lsd.") => lsd(p),
        "front.caster_adjust_deg" => matches!(p.front.suspension, Suspension::DoubleWishbone(_)),
        "front.spring_rate" => !matches!(
            p.front.suspension,
            Suspension::LeafAxle(_) | Suspension::TransverseLeaf(_)
        ),
        "rear.spring_rate" => !matches!(p.rear.suspension, Suspension::LeafAxle(_)),
        "driveline.ratio_5" => p.driveline.ratios.len() >= 5,
        // (Without synchromesh a change takes as long as matching the speeds takes.)
        "driveline.upshift_cut" => p.driveline.crash_box.is_none(),
        "tyre.front.pressure" | "tyre.rear.pressure" => is_city(p) || is_cup(p),
        "rear.beam_bar_mm" => is_cup(p),
        // (The city car's rear springs sit on its swinging arms: the physics does not
        // settle the car on a moved perch there.)
        "rear.perch_offset" => !is_city(p),
        // (The city car's radial rate is its inflation pressure's.)
        "tyre.front.radial_stiffness" | "tyre.rear.radial_stiffness" => !is_city(p) && !is_cup(p),
        _ => true,
    }
}

/// The tunables of a car (those that `applies` to its parameters), with their registry
/// index (the drawer's rows).
pub fn for_car(p: &CarParams) -> impl Iterator<Item = (usize, &'static Tunable)> + '_ {
    all()
        .iter()
        .enumerate()
        .filter(move |(_, t)| applies(t, p))
}

/// A tunable's allowed range on a car: the registry's, except where a car's own default
/// lies outside it (the small hatchback's clutch).
pub fn range(t: &Tunable, kind: crate::cars::CarKind) -> (f64, f64) {
    use crate::cars::CarKind;
    match (kind, t.name) {
        (CarKind::Hatchback4x4, "driveline.clutch_capacity") => (60.0, 400.0),
        (CarKind::CityCar, "driveline.clutch_capacity") => (30.0, 200.0),
        (CarKind::CityCar, "brakes.max_torque") => (500.0, 4000.0),
        // (The race car's rear-line valve puts over 90 % of the braking in front:
        // `m7_physics::cars::cup_hatchback::CUP_REAR_VALVE`.)
        (CarKind::CupHatchback, "brakes.bias") => (0.70, 0.98),
        _ => (t.min, t.max),
    }
}

/// Checks across fields after a set of changes (the per-entry range is checked first).
pub fn validate(p: &CarParams) -> Result<(), String> {
    let d = &p.driveline;
    if d.launch_full_rpm < d.launch_bite_rpm + 200.0 {
        return Err(format!(
            "driveline.launch_full_rpm ({:.0}) must be at least 200 rpm above driveline.launch_bite_rpm ({:.0})",
            d.launch_full_rpm, d.launch_bite_rpm
        ));
    }
    for (i, w) in d.ratios.windows(2).enumerate() {
        if w[1] >= w[0] {
            return Err(format!(
                "gear ratios must decrease: ratio_{} ({}) >= ratio_{} ({})",
                i + 2,
                w[1],
                i + 1,
                w[0]
            ));
        }
    }
    Ok(())
}

/// Whether a tunable is an integer.
pub fn is_integer(t: &Tunable) -> bool {
    t.unit == "modes"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_unique_and_well_formed() {
        let mut seen = std::collections::HashSet::new();
        for t in registry() {
            assert!(seen.insert(t.name), "duplicate tunable {}", t.name);
            assert!(t.name.contains('.'), "{} not dotted", t.name);
            assert!(
                t.name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_'),
                "{}",
                t.name
            );
            assert!(t.min < t.max, "{} range", t.name);
            assert!(!t.desc.is_empty());
        }
    }

    #[test]
    fn every_tunable_in_exactly_one_known_group() {
        let mut total = 0;
        for g in Group::ALL {
            let n = registry().iter().filter(|t| t.group == g).count();
            assert!(n > 0, "empty group {:?}", g);
            total += n;
        }
        assert_eq!(total, registry().len());
        let keys: std::collections::HashSet<_> = Group::ALL.iter().map(|g| g.key()).collect();
        assert_eq!(keys.len(), Group::ALL.len());
        for t in registry() {
            assert!(
                !t.label.is_empty() && t.label.len() <= 32,
                "{} label",
                t.name
            );
        }
    }

    /// The `rebuild` flag matches what the physics does: a rebuild takes a model rebuild
    /// (tens of ms), a per-step change is a field swap (well under a millisecond).
    #[test]
    fn rebuild_flag_matches_physics() {
        let mut car = m7_physics::Car::new(CarParams::roadster());
        for t in registry() {
            let mut p = car.params().clone();
            let d = (t.get)(&p);
            let mut x = d + 0.1 * (t.max - t.min);
            if x > t.max {
                x = d - 0.1 * (t.max - t.min);
            }
            if is_integer(t) {
                x = x.round();
            }
            (t.set)(&mut p, x);
            if validate(&p).is_err() {
                continue;
            }
            // (The model's own decision, not a timing: deterministic under any load.)
            assert_eq!(
                car.needs_rebuild(&p),
                t.rebuild,
                "{}: rebuild flag {} but the model says {}",
                t.name,
                t.rebuild,
                car.needs_rebuild(&p)
            );
            car.apply_params(p)
                .unwrap_or_else(|e| panic!("{}: {e}", t.name));
            let mut back = car.params().clone();
            (t.set)(&mut back, d);
            car.apply_params(back).unwrap();
        }
    }

    #[test]
    fn defaults_within_range() {
        let p = CarParams::roadster();
        for t in registry() {
            let v = (t.get)(&p);
            assert!(
                v.is_finite() && v >= t.min - 1e-9 && v <= t.max + 1e-9,
                "{} default {} outside [{}, {}]",
                t.name,
                v,
                t.min,
                t.max
            );
        }
        validate(&p).unwrap();
    }

    /// Each car lists only the tunables it has (the hatchback 4x4: no limited-slip
    /// settings with its open differentials, no caster shims on its struts, no rear coil
    /// rate on its leaf springs); every listed default is within its range for that car,
    /// and every listed tunable changes something on that car's model.
    #[test]
    fn tunables_list_per_car() {
        use crate::cars::CarKind;
        let names = |k: CarKind| -> Vec<&str> {
            for_car(&k.params()).map(|(_, t)| t.name).collect()
        };
        assert_eq!(names(CarKind::Roadster).len(), registry().len(), "the roadster has them all");
        let h = names(CarKind::Hatchback4x4);
        for n in ["lsd.preload", "lsd.ramp_drive", "lsd.ramp_coast", "front.caster_adjust_deg", "rear.spring_rate"] {
            assert!(!h.contains(&n), "{n} listed on the hatchback 4x4");
        }
        for n in ["front.spring_rate", "rear.bump_damping", "front.arb_rate", "driveline.ratio_5", "brakes.bias"] {
            assert!(h.contains(&n), "{n} missing on the hatchback 4x4");
        }
        for k in CarKind::ALL {
            let p = k.params();
            validate(&p).unwrap();
            let mut car = m7_physics::Car::new(p.clone());
            for (_, t) in for_car(&p) {
                let (lo, hi) = range(t, k);
                let v = (t.get)(&p);
                assert!(v >= lo - 1e-9 && v <= hi + 1e-9, "{k:?} {} default {v} outside [{lo}, {hi}]", t.name);
                // Within the range, a change reaches the model: either a rebuild or a
                // per-step field that differs (never a value nothing reads).
                let mut q = p.clone();
                let x = if v + 0.1 * (hi - lo) <= hi { v + 0.1 * (hi - lo) } else { v - 0.1 * (hi - lo) };
                (t.set)(&mut q, if is_integer(t) { x.round() } else { x });
                if validate(&q).is_err() {
                    continue;
                }
                assert!(((t.get)(&q) - v).abs() > 1e-12, "{k:?} {}", t.name);
                car.apply_params(q).unwrap_or_else(|e| panic!("{k:?} {}: {e}", t.name));
                car.apply_params(p.clone()).unwrap();
            }
        }
    }

    /// The city car's own tunables: tyre pressures, on that car only; the common list is
    /// what it was (the roadster's). Its tyre set is a fitted part (`fit_city_tyres`). A
    /// pressure or a set chosen here gives the very tyres the physics builds for it,
    /// whichever is chosen first.
    #[test]
    fn city_car_tyre_pressures_and_set() {
        use crate::cars::CarKind;
        use m7_physics::cars::city_car as cc;
        let extra = ["tyre.front.pressure", "tyre.rear.pressure"];
        // (And the cup hatchback's bar in its twist beam.)
        assert_eq!(all().len(), registry().len() + extra.len() + 1);
        assert!(registry().iter().all(|t| !extra.contains(&t.name)));
        let city = CarKind::CityCar.params();
        let listed: Vec<&str> = for_car(&city).map(|(_, t)| t.name).collect();
        for n in extra {
            assert!(listed.contains(&n), "{n} missing on the city car");
            let t = find(n).unwrap();
            for other in [CarKind::Roadster, CarKind::Hatchback4x4] {
                let p = other.params();
                assert!(!applies(t, &p), "{n} listed on {other:?}");
                // (And writing it there changes nothing.)
                let mut q = p.clone();
                (t.set)(&mut q, 1.0);
                assert_eq!(format!("{q:?}"), format!("{p:?}"));
            }
        }
        // What the city car does not have: a fifth gear, a front coil rate (a transverse
        // leaf), limited-slip settings, a synchromesh change's fuel cut.
        for n in ["driveline.ratio_5", "front.spring_rate", "lsd.preload", "driveline.upshift_cut"] {
            assert!(!listed.contains(&n), "{n} listed on the city car");
        }
        for n in ["driveline.ratio_4", "rear.spring_rate", "brakes.bias", "rear.bump_damping"] {
            assert!(listed.contains(&n), "{n} missing on the city car");
        }
        let get = |p: &CarParams, n: &str| (find(n).unwrap().get)(p);
        let set = |p: &mut CarParams, n: &str, v: f64| (find(n).unwrap().set)(p, v);
        assert!((get(&city, "tyre.front.pressure") - cc::PRESSURE_FRONT).abs() < 1e-12);
        assert!((get(&city, "tyre.rear.pressure") - cc::PRESSURE_REAR).abs() < 1e-12);
        assert_eq!(city_tyres(&city), Some(CityTyres::Radial));
        assert_eq!(city_tyres(&CarKind::Roadster.params()), None);
        for set in CityTyres::ALL {
            assert_eq!(city_tyres_by_key(city_tyres_key(set)), Some(set));
        }
        assert_eq!(city_tyres_by_key("slicks"), None);
        let same = |a: &m7_physics::tyre::TyreParams, b: &m7_physics::tyre::TyreParams, what: &str| {
            for (x, y) in [
                (a.k_radial, b.k_radial),
                (a.ky1, b.ky1),
                (a.carcass_ky, b.carcass_ky),
                (a.carcass_kx, b.carcass_kx),
                (a.rolling_resistance, b.rolling_resistance),
                (a.muy, b.muy),
                (a.mux, b.mux),
                (a.kx, b.kx),
                (a.cy, b.cy),
                (a.ey, b.ey),
                (a.camber_thrust, b.camber_thrust),
            ] {
                assert!((x - y).abs() <= 1e-9 * y.abs(), "{what}: {x} vs {y}");
            }
        };
        for tyre_set in CityTyres::ALL {
            for (pf, pr) in [(1.2, 1.6), (0.9, 2.2), (2.0, 1.0)] {
                // Pressures first, then the set; and the set first, then the pressures.
                for set_first in [false, true] {
                    let mut p = city.clone();
                    if set_first {
                        fit_city_tyres(&mut p, tyre_set);
                    }
                    set(&mut p, "tyre.front.pressure", pf);
                    set(&mut p, "tyre.rear.pressure", pr);
                    if !set_first {
                        fit_city_tyres(&mut p, tyre_set);
                    }
                    let want = cc::params_with(tyre_set, pf, pr);
                    same(&p.tyre_front, &want.tyre_front, "front");
                    same(&p.tyre_rear, &want.tyre_rear, "rear");
                    assert_eq!(city_tyres(&p), Some(tyre_set));
                    assert!((get(&p, "tyre.front.pressure") - pf).abs() < 1e-9);
                    assert!((get(&p, "tyre.rear.pressure") - pr).abs() < 1e-9);
                    validate(&p).unwrap();
                    // Applied to a running car without rebuilding it.
                    let mut sim = crate::sim::Sim::new();
                    sim.set_car(CarKind::CityCar);
                    assert!(sim.apply_params(p).unwrap(), "tyres swap in place");
                }
            }
        }
        // A softer front tyre gives less cornering stiffness there (more understeer), a
        // softer rear less at the back.
        let mut p = city.clone();
        set(&mut p, "tyre.front.pressure", 0.9);
        assert!(p.tyre_front.ky1 < city.tyre_front.ky1 && p.tyre_front.rolling_resistance > city.tyre_front.rolling_resistance);
        assert_eq!(p.tyre_rear.ky1, city.tyre_rear.ky1);
    }

    #[test]
    fn set_get_round_trip() {
        for t in registry() {
            for frac in [0.0, 0.37, 1.0] {
                let mut p = CarParams::roadster();
                let mut x = t.min + frac * (t.max - t.min);
                if is_integer(t) {
                    x = x.round();
                }
                (t.set)(&mut p, x);
                let got = (t.get)(&p);
                assert!(
                    (got - x).abs() <= 1e-9 * x.abs().max(1.0),
                    "{}: set {} got {}",
                    t.name,
                    x,
                    got
                );
                // Other entries are untouched, except the coupled brake pair.
                let d = CarParams::roadster();
                for o in registry() {
                    if o.name == t.name
                        || (o.name.starts_with("brakes.")
                            && t.name.starts_with("brakes.")
                            && o.name != "brakes.handbrake"
                            && t.name != "brakes.handbrake")
                    {
                        continue;
                    }
                    assert!(
                        ((o.get)(&p) - (o.get)(&d)).abs() < 1e-9,
                        "setting {} changed {}",
                        t.name,
                        o.name
                    );
                }
            }
        }
    }

    /// The cup hatchback's tunables: its pressures read back what its default tyres are
    /// inflated to and a change round-trips; the bar in its twist beam reads the physics' diameter and
    /// a new diameter round-trips; changing tyre set changes the tyres' size; the list has
    /// what a race car is set up with (camber, toe, springs, dampers, both bars, brake
    /// bias, final drive), not the radial rate the pressure sets. On the other cars: no
    /// beam bar, and the pressures only on the city car.
    #[test]
    fn cup_hatchback_tunables() {
        use crate::cars::CarKind;
        use m7_physics::cars::cup_hatchback as ch;
        let mut p = CarKind::CupHatchback.params();
        let get = |p: &CarParams, n: &str| (find(n).unwrap().get)(p);
        assert!((get(&p, "tyre.front.pressure") - ch::SLICK_PRESSURE).abs() < 1e-6);
        assert!((get(&p, "rear.beam_bar_mm") - 1000.0 * ch::REAR_BAR).abs() < 1e-6);
        (find("tyre.rear.pressure").unwrap().set)(&mut p, 1.6);
        assert!((get(&p, "tyre.rear.pressure") - 1.6).abs() < 1e-6);
        (find("rear.beam_bar_mm").unwrap().set)(&mut p, 18.0);
        assert!((get(&p, "rear.beam_bar_mm") - 18.0).abs() < 1e-6);
        (find("rear.beam_bar_mm").unwrap().set)(&mut p, 0.0);
        assert!(get(&p, "rear.beam_bar_mm").abs() < 1e-6);
        validate(&p).unwrap();
        let r = p.tyre_front.radius;
        fit_cup_tyres(&mut p, CupTyres::Road);
        assert_eq!(cup_tyres(&p), Some(CupTyres::Road));
        assert!((p.tyre_front.radius - ch::ROAD_RADIUS).abs() < 1e-9 && p.tyre_front.radius != r);
        assert!((get(&p, "tyre.front.pressure") - ch::ROAD_PRESSURE_FRONT).abs() < 1e-6);
        let p = CarKind::CupHatchback.params();
        let names: Vec<&str> = for_car(&p).map(|(_, t)| t.name).collect();
        for n in ["tyre.front.pressure", "rear.beam_bar_mm", "brakes.bias", "driveline.final_drive"] {
            assert!(names.contains(&n), "{n} missing: {names:?}");
        }
        for part in ["camber", "toe", "spring", "damp", "arb"] {
            assert!(names.iter().any(|n| n.contains(part)), "nothing with {part}: {names:?}");
        }
        assert!(!names.contains(&"tyre.front.radial_stiffness"));
        for k in [CarKind::Roadster, CarKind::Hatchback4x4, CarKind::CityCar] {
            let p = k.params();
            let names: Vec<&str> = for_car(&p).map(|(_, t)| t.name).collect();
            assert!(!names.contains(&"rear.beam_bar_mm"), "{k:?}");
            assert_eq!(names.contains(&"tyre.front.pressure"), k == CarKind::CityCar, "{k:?}");
        }
    }
}
