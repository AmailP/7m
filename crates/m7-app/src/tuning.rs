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
        desc: "Front share of brake torque (total kept), before the valve in the rear line on a car that has one. Lower = rears lock earlier, car rotates under braking.",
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
        desc: "Total brake torque of all four wheels at full pedal (bias kept), before the valve in the rear line on a car that has one.",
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
    v.push(Tunable {
        // (Both axles' of a car with a transfer case: with one of them longer they would fight each other in four-wheel drive.)
        set: |p, v| {
            if let Some(t) = &mut p.drive.transfer {
                t.final_drive *= v / p.driveline.final_drive;
            }
            p.driveline.final_drive = v;
        },
        ..f!(Group::Driveline, "Final drive", "driveline.final_drive", "-", 2.5, 5.5, "Final-drive ratio, of both axles on a car that drives all four wheels. Higher = more wheel torque, more wheelspin, lower top speed per gear.", p => p.driveline.final_drive)
    });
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

/// Whether a tunable is a tyre's inflation pressure (the tyre's stiffnesses follow it).
pub fn is_pressure(t: &Tunable) -> bool {
    t.unit == "bar"
}

/// A tyre set of a car that has a choice of them (`cars::options::Role::Tyres`): a fitted
/// part like the engine, chosen in the drawer and kept in a setup as `"tyres"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TyreChoice {
    pub kind: crate::cars::CarKind,
    /// Its place in the car's file.
    pub index: usize,
}

impl TyreChoice {
    fn set(self) -> &'static m7_physics::car_file::TyreSet {
        &self.kind.file().physics.tyres[self.index]
    }

    /// Its name in a setup file, `car.json` and on the control channel.
    pub fn key(self) -> &'static str {
        &self.set().key
    }

    /// Its name shown to the player.
    pub fn name(self) -> &'static str {
        &self.set().name
    }
}

/// The tyre set on car `kind` with these parameters (None: a car without a choice).
pub fn tyres_of(kind: crate::cars::CarKind, p: &CarParams) -> Option<TyreChoice> {
    tyre_choices(kind).get(kind.file().fitted_tyres(p)).copied()
}

/// The sets car `kind` can wear, its file's (empty: it gives the player no choice).
pub fn tyre_choices(kind: crate::cars::CarKind) -> Vec<TyreChoice> {
    let choice = crate::cars::options::find(kind, crate::cars::options::Role::Tyres).is_some();
    let n = if choice { kind.file().physics.tyres.len() } else { 0 };
    (0..n).map(|index| TyreChoice { kind, index }).collect()
}

/// One of car `kind`'s sets by key.
pub fn tyres_by_key(kind: crate::cars::CarKind, key: &str) -> Option<TyreChoice> {
    tyre_choices(kind)
        .into_iter()
        .find(|s| s.key() == key.trim())
}

/// Fit a set to parameters of its car.
pub fn fit_tyres(p: &mut CarParams, set: TyreChoice) {
    set.kind.file().fit_tyres(p, set.index)
}

/// Every tunable: the common ones (`registry`), then each car's own
/// (`cars::game::Game::rows`, in the cars' order; two cars may have one of the same
/// name, each its own).
pub fn all() -> &'static [Tunable] {
    &tables().all
}

struct Tables {
    all: Vec<Tunable>,
    /// The car whose own each one is (None: a common one).
    owner: Vec<Option<crate::cars::CarKind>>,
    /// How many are common.
    common: usize,
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut all = build();
        let common = all.len();
        let mut owner = vec![None; common];
        for kind in crate::cars::CarKind::all() {
            let own: Vec<Tunable> = kind.game().rows.iter().map(|r| r.tunable()).collect();
            owner.extend(own.iter().map(|_| Some(kind)));
            all.extend(own);
        }
        Tables { all, owner, common }
    })
}

/// The common tunables' names, for a car's file (`cars::game`), which is read before the cars
/// are there.
pub fn common_names() -> &'static [&'static str] {
    static NAMES: OnceLock<Vec<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| build().iter().map(|t| t.name).collect())
}

/// The tunables every car is described with (the roadster has them all); `all` adds those
/// only one car has.
pub fn registry() -> &'static [Tunable] {
    let t = tables();
    &t.all[..t.common]
}

/// A common tunable by name (a car's own: `find_on`, on that car). The game looks one up
/// on the driven car (`find_on`, `named`); the tests by name.
#[cfg(test)]
pub fn find(name: &str) -> Option<&'static Tunable> {
    registry().iter().find(|t| t.name == name)
}

/// Every tunable of that name: the common one, or each car's own (two cars may have one
/// of the same name).
pub fn named(name: &str) -> impl Iterator<Item = &'static Tunable> + '_ {
    all().iter().filter(move |t| t.name == name)
}

/// Entry `i` of `all` read on car `kind`: 0 for another car's own one, which it does not
/// have (as each car's own read on the others before they were each car's own).
pub fn value_on(i: usize, kind: crate::cars::CarKind, p: &CarParams) -> f64 {
    match tables().owner[i] {
        Some(owner) if owner != kind => 0.0,
        _ => (all()[i].get)(p),
    }
}

/// The tunable of that name on car `kind` with these parameters (None: it has none).
pub fn find_on(kind: crate::cars::CarKind, p: &CarParams, name: &str) -> Option<&'static Tunable> {
    for_car(kind, p)
        .find(|(_, t)| t.name == name)
        .map(|(_, t)| t)
}

/// Whether a tunable exists on car `kind` with these parameters: a car's own tunables on
/// that car only; of the common ones, the limited-slip settings only with a limited-slip
/// differential, the caster adjustment only on a double-wishbone front (shimmed upper
/// ball joint), a spring rate only where the axle has coil springs (a leaf-sprung axle's
/// rate is in the leaf), a gear only if the gearbox has it, the timings of a synchromesh
/// change only with synchromesh, a radial rate only on a car without tyre pressures of
/// its own (theirs is the pressure's), and none the car leaves out
/// (`cars::game::Game::hidden_rows`). The others are on every car. (`i`: its index in
/// `all`.)
fn applies_at(i: usize, kind: crate::cars::CarKind, p: &CarParams) -> bool {
    use m7_physics::driveline::DiffKind;
    use m7_physics::params::Suspension;
    let tables = tables();
    if let Some(owner) = tables.owner[i] {
        return owner == kind;
    }
    let t = &tables.all[i];
    if kind.game().hidden_rows.iter().any(|n| n == t.name) {
        return false;
    }
    let lsd = |p: &CarParams| {
        p.drive.drive.diff == DiffKind::ClutchLsd
            || p.drive
                .transfer
                .as_ref()
                .is_some_and(|t| t.drive.diff == DiffKind::ClutchLsd)
    };
    // (A car's own pressures set its tyres' radial rates.)
    let own_pressures = || {
        tables
            .all
            .iter()
            .zip(&tables.owner)
            .any(|(t, o)| *o == Some(kind) && is_pressure(t))
    };
    match t.name {
        n if n.starts_with("lsd.") => lsd(p),
        "front.caster_adjust_deg" => matches!(p.front.suspension, Suspension::DoubleWishbone(_)),
        "front.spring_rate" => !matches!(
            p.front.suspension,
            Suspension::LeafAxle(_) | Suspension::SteeredLeafAxle(_) | Suspension::TransverseLeaf(_)
        ),
        "rear.spring_rate" => !matches!(p.rear.suspension, Suspension::LeafAxle(_)),
        "driveline.ratio_5" => p.driveline.ratios.len() >= 5,
        // (Without synchromesh a change takes as long as matching the speeds takes.)
        "driveline.upshift_cut" => p.driveline.crash_box.is_none(),
        "tyre.front.radial_stiffness" | "tyre.rear.radial_stiffness" => !own_pressures(),
        _ => true,
    }
}

/// The tunables of car `kind` with these parameters (those that exist on it), with
/// their index in `all` (the drawer's rows).
pub fn for_car(
    kind: crate::cars::CarKind,
    p: &CarParams,
) -> impl Iterator<Item = (usize, &'static Tunable)> + '_ {
    all()
        .iter()
        .enumerate()
        .filter(move |(i, _)| applies_at(*i, kind, p))
}

/// A tunable's allowed range on a car: the registry's, except where a car's own default
/// lies outside it (`cars::game::Game::ranges`).
pub fn range(t: &Tunable, kind: crate::cars::CarKind) -> (f64, f64) {
    kind.game()
        .ranges
        .iter()
        .find(|(name, _, _)| name == t.name)
        .map_or((t.min, t.max), |&(_, min, max)| (min, max))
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
        let mut car = m7_physics::Car::new(crate::cars::CarKind::Scheggia.params());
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
        let p = crate::cars::CarKind::Scheggia.params();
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
            for_car(k, &k.params()).map(|(_, t)| t.name).collect()
        };
        assert_eq!(names(CarKind::Scheggia).len(), registry().len(), "la Scheggia has them all");
        let h = names(CarKind::Camoscio);
        for n in ["lsd.preload", "lsd.ramp_drive", "lsd.ramp_coast", "front.caster_adjust_deg", "rear.spring_rate"] {
            assert!(!h.contains(&n), "{n} listed on il Camoscio");
        }
        for n in ["front.spring_rate", "rear.bump_damping", "front.arb_rate", "driveline.ratio_5", "brakes.bias"] {
            assert!(h.contains(&n), "{n} missing on il Camoscio");
        }
        // (Each car in its own thread: the cars are independent.)
        crate::par::par_map(&CarKind::ALL, |&k| {
            let p = k.params();
            validate(&p).unwrap();
            let mut car = m7_physics::Car::new(p.clone());
            for (_, t) in for_car(k, &p) {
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
        });
    }

    /// The city car's own tunables: tyre pressures, on that car only; the common list is
    /// what it was (the roadster's). Its tyre set is a fitted part (`fit_tyres`). A
    /// pressure or a set chosen here gives the very tyres the physics builds for it,
    /// whichever is chosen first.
    #[test]
    fn piera_tyre_pressures_and_set() {
        use crate::cars::CarKind;
        let sets = &CarKind::Piera.file().physics.tyres;
        let extra = ["tyre.front.pressure", "tyre.rear.pressure"];
        // (Every car's own come after the common ones: the city car's are its pressures,
        // the cup hatchback's its pressures and its rear beam's bar.)
        let own =
            |k: CarKind| -> Vec<&str> { k.game().rows.iter().map(|r| r.tunable().name).collect() };
        assert_eq!(own(CarKind::Piera), extra);
        assert_eq!(
            own(CarKind::Peperina),
            [
                "tyre.front.pressure",
                "tyre.rear.pressure",
                "rear.beam_bar_mm"
            ]
        );
        assert!(own(CarKind::Scheggia).is_empty() && own(CarKind::Camoscio).is_empty());
        // (The cars added since pin their own in their own tests.)
        let later: usize = CarKind::ALL.iter().skip(4).map(|&k| own(k).len()).sum();
        assert_eq!(all().len(), registry().len() + 2 + 3 + later);
        // How many each car lists (the drawer's rows).
        let count = |k: CarKind| for_car(k, &k.params()).count();
        assert_eq!(
            [CarKind::Scheggia, CarKind::Camoscio, CarKind::Piera, CarKind::Peperina]
                .map(|k| (k, count(k))),
            [
                (CarKind::Scheggia, 109),
                (CarKind::Camoscio, 104),
                (CarKind::Piera, 101),
                (CarKind::Peperina, 106)
            ]
        );
        assert!(registry().iter().all(|t| !extra.contains(&t.name)));
        let piera = CarKind::Piera.params();
        let listed: Vec<&str> = for_car(CarKind::Piera, &piera).map(|(_, t)| t.name).collect();
        for n in extra {
            assert!(listed.contains(&n), "{n} missing on la Piera");
            let t = find_on(CarKind::Piera, &piera, n).unwrap();
            for other in [CarKind::Scheggia, CarKind::Camoscio] {
                let p = other.params();
                assert!(!for_car(other, &p).any(|(_, x)| std::ptr::eq(x, t)), "{n} listed on {other:?}");
                // (And it cannot be reached there to be written.)
                assert!(find_on(other, &p, n).is_none(), "{n} on {other:?}");
            }
        }
        // What the city car does not have: a fifth gear, a front coil rate (a transverse
        // leaf), limited-slip settings, a synchromesh change's fuel cut.
        for n in ["driveline.ratio_5", "front.spring_rate", "lsd.preload", "driveline.upshift_cut"] {
            assert!(!listed.contains(&n), "{n} listed on la Piera");
        }
        for n in ["driveline.ratio_4", "rear.spring_rate", "brakes.bias", "rear.bump_damping"] {
            assert!(listed.contains(&n), "{n} missing on la Piera");
        }
        let get = |p: &CarParams, n: &str| (find_on(CarKind::Piera, p, n).unwrap().get)(p);
        let set = |p: &mut CarParams, n: &str, v: f64| (find_on(CarKind::Piera, p, n).unwrap().set)(p, v);
        assert!((get(&piera, "tyre.front.pressure") - 1.2).abs() < 1e-12);
        assert!((get(&piera, "tyre.rear.pressure") - 1.6).abs() < 1e-12);
        let key = |p: &CarParams| tyres_of(CarKind::Piera, p).map(|s| s.key());
        assert_eq!(key(&piera), Some("radial"));
        assert_eq!(tyres_of(CarKind::Scheggia, &CarKind::Scheggia.params()), None);
        assert_eq!(tyre_choices(CarKind::Piera).len(), 2);
        for set in tyre_choices(CarKind::Piera) {
            assert_eq!(tyres_by_key(CarKind::Piera, set.key()), Some(set));
            assert_eq!(set.name(), sets[set.index].name);
        }
        assert_eq!(tyres_by_key(CarKind::Piera, "slicks"), None);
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
        for (i, tyre_set) in sets.iter().enumerate() {
            let choice = TyreChoice { kind: CarKind::Piera, index: i };
            for (pf, pr) in [(1.2, 1.6), (0.9, 2.2), (2.0, 1.0)] {
                // Pressures first, then the set; and the set first, then the pressures.
                for set_first in [false, true] {
                    let mut p = piera.clone();
                    if set_first {
                        fit_tyres(&mut p, choice);
                    }
                    set(&mut p, "tyre.front.pressure", pf);
                    set(&mut p, "tyre.rear.pressure", pr);
                    if !set_first {
                        fit_tyres(&mut p, choice);
                    }
                    same(&p.tyre_front, &tyre_set.front.at_pressure(pf), "front");
                    same(&p.tyre_rear, &tyre_set.rear.at_pressure(pr), "rear");
                    assert_eq!(tyres_of(CarKind::Piera, &p), Some(choice));
                    assert!((get(&p, "tyre.front.pressure") - pf).abs() < 1e-9);
                    assert!((get(&p, "tyre.rear.pressure") - pr).abs() < 1e-9);
                    validate(&p).unwrap();
                    // Applied to a running car without rebuilding it.
                    let mut sim = crate::sim::Sim::new();
                    sim.set_car(0, CarKind::Piera);
                    assert!(sim.cars[0].apply_params(p).unwrap(), "tyres swap in place");
                }
            }
        }
        // A softer front tyre gives less cornering stiffness there (more understeer), a
        // softer rear less at the back.
        let mut p = piera.clone();
        set(&mut p, "tyre.front.pressure", 0.9);
        assert!(p.tyre_front.ky1 < piera.tyre_front.ky1 && p.tyre_front.rolling_resistance > piera.tyre_front.rolling_resistance);
        assert_eq!(p.tyre_rear.ky1, piera.tyre_rear.ky1);
    }

    /// Whatever a player moves, a car stays on the tyres it is on: every tunable of every car with a
    /// choice of tyres, on every set.
    #[test]
    fn no_tunable_changes_which_tyres_are_on() {
        use crate::cars::CarKind;
        for kind in CarKind::ALL {
            for on in tyre_choices(kind) {
                let mut p = kind.params();
                fit_tyres(&mut p, on);
                for (_, t) in for_car(kind, &p.clone()) {
                    for x in [t.min, t.max] {
                        let mut q = p.clone();
                        (t.set)(&mut q, x);
                        assert_eq!(tyres_of(kind, &q), Some(on), "{kind:?} on {}: {} at {x}", on.key(), t.name);
                    }
                }
            }
        }
    }

    #[test]
    fn set_get_round_trip() {
        for t in registry() {
            for frac in [0.0, 0.37, 1.0] {
                let mut p = crate::cars::CarKind::Scheggia.params();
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
                let d = crate::cars::CarKind::Scheggia.params();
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

    /// La Gipippa's drawer: her tyres' pressures as the manual gives them, no row that acts on nothing (her springs are leaves,
    /// her axles rigid), and a final drive that moves both axles together, as on il Camoscio.
    #[test]
    fn gipippa_tunables() {
        use crate::cars::CarKind;
        let k = CarKind::Gipippa;
        let mut p = k.params();
        let t = |p: &CarParams, n: &str| find_on(k, p, n).unwrap();
        // (28 psi in the file's radial rate; the row says 1.93 bar.)
        for n in ["tyre.front.pressure", "tyre.rear.pressure"] {
            assert!(((t(&p, n).get)(&p) - 1.93).abs() < 1e-3, "{n}: {}", (t(&p, n).get)(&p));
        }
        let names: Vec<&str> = for_car(k, &p).map(|(_, t)| t.name).collect();
        for n in ["front.spring_rate", "rear.spring_rate", "front.camber_deg", "rear.camber_deg", "rear.toe_in_deg", "lsd.preload"] {
            assert!(!names.contains(&n), "{n} listed");
        }
        for n in ["front.toe_in_deg", "front.bump_damping", "brakes.bias", "driveline.ratio_5", "driveline.final_drive"] {
            assert!(names.contains(&n), "{n} missing");
        }
        (t(&p, "driveline.final_drive").set)(&mut p, 2.73);
        assert_eq!(p.driveline.final_drive, 2.73);
        assert!((p.drive.transfer.as_ref().unwrap().final_drive - 2.73).abs() < 1e-12);
        let c = CarKind::Camoscio;
        let mut p = c.params();
        let ratio = |p: &CarParams| p.drive.transfer.as_ref().unwrap().final_drive / p.driveline.final_drive;
        let before = ratio(&p);
        (find_on(c, &p, "driveline.final_drive").unwrap().set)(&mut p, 4.0);
        assert!((ratio(&p) - before).abs() < 1e-12);
    }

    /// The cup hatchback's tunables: its pressures read back what its default tyres are
    /// inflated to and a change round-trips; the bar in its twist beam reads the physics' diameter and
    /// a new diameter round-trips; changing tyre set changes the tyres' size; the list has
    /// what a race car is set up with (camber, toe, springs, dampers, both bars, brake
    /// bias, final drive), not the radial rate the pressure sets. On the other cars: no
    /// beam bar, and the pressures only on the city car.
    #[test]
    fn peperina_tunables() {
        use crate::cars::CarKind;
        let mut p = CarKind::Peperina.params();
        let peperina = CarKind::Peperina;
        let t = |p: &CarParams, n: &str| find_on(peperina, p, n).unwrap();
        let get = |p: &CarParams, n: &str| (t(p, n).get)(p);
        assert!((get(&p, "tyre.front.pressure") - 1.9).abs() < 1e-6);
        assert!((get(&p, "rear.beam_bar_mm") - 28.0).abs() < 1e-6);
        (t(&p, "tyre.rear.pressure").set)(&mut p, 1.6);
        assert!((get(&p, "tyre.rear.pressure") - 1.6).abs() < 1e-6);
        (t(&p, "rear.beam_bar_mm").set)(&mut p, 18.0);
        assert!((get(&p, "rear.beam_bar_mm") - 18.0).abs() < 1e-6);
        (t(&p, "rear.beam_bar_mm").set)(&mut p, 0.0);
        assert!(get(&p, "rear.beam_bar_mm").abs() < 1e-6);
        validate(&p).unwrap();
        let r = p.tyre_front.radius;
        fit_tyres(&mut p, tyres_by_key(peperina, "road").unwrap());
        assert_eq!(tyres_of(peperina, &p).map(|s| s.key()), Some("road"));
        assert!((p.tyre_front.radius - 0.29155).abs() < 1e-9 && p.tyre_front.radius != r);
        assert!((get(&p, "tyre.front.pressure") - 2.1).abs() < 1e-6);
        let p = CarKind::Peperina.params();
        let names: Vec<&str> = for_car(peperina, &p).map(|(_, t)| t.name).collect();
        for n in ["tyre.front.pressure", "rear.beam_bar_mm", "brakes.bias", "driveline.final_drive"] {
            assert!(names.contains(&n), "{n} missing: {names:?}");
        }
        for part in ["camber", "toe", "spring", "damp", "arb"] {
            assert!(names.iter().any(|n| n.contains(part)), "nothing with {part}: {names:?}");
        }
        assert!(!names.contains(&"tyre.front.radial_stiffness"));
        for k in [CarKind::Scheggia, CarKind::Camoscio, CarKind::Piera] {
            let p = k.params();
            let names: Vec<&str> = for_car(k, &p).map(|(_, t)| t.name).collect();
            assert!(!names.contains(&"rear.beam_bar_mm"), "{k:?}");
            assert_eq!(names.contains(&"tyre.front.pressure"), k == CarKind::Piera, "{k:?}");
        }
    }
    /// The saloon's tunables: its pressures read 1.8 / 2.0 bar and round-trip, moving the
    /// radial rate and nothing else; its springs are listed by their rates at the springs
    /// themselves (48.2 and 25 kN/m), which set the unit rates the physics uses through
    /// the lever ratios, and round-trip; the common "at the unit" rates and a rear camber
    /// or toe (a rigid axle) are not listed; dampers, the front bar, the brake balance
    /// and the front alignment are. A spring's rate at the spring is listed only on
    /// a car whose own file asks for that row.
    #[test]
    fn paciosa_tunables() {
        use crate::cars::CarKind;
        // The springs themselves [N/m] (275 lb/in as catalogued; 25 kN/m assumed) and what they come to
        // at the units, through the lever ratios (the seat at 200 mm of the front arm's 326).
        let springs = (275.0 * 175.127, 25_000.0);
        let lever = 0.200 / 0.326;
        let k = CarKind::Paciosa;
        let p0 = k.params();
        let mut p = p0.clone();
        let t = |p: &CarParams, n: &str| find_on(k, p, n).unwrap();
        let get = |p: &CarParams, n: &str| (t(p, n).get)(p);
        assert!((get(&p, "tyre.front.pressure") - 1.8).abs() < 1e-9);
        assert!((get(&p, "tyre.rear.pressure") - 2.0).abs() < 1e-9);
        (t(&p, "tyre.front.pressure").set)(&mut p, 2.2);
        assert!((get(&p, "tyre.front.pressure") - 2.2).abs() < 1e-9);
        assert!((p.tyre_front.k_radial - p0.tyre_front.k_radial * 2.2 / 1.8).abs() < 1e-6);
        // (Nothing else of the tyre follows the pressure: said in the tunable's text.)
        let mut q = p.clone();
        q.tyre_front.k_radial = p0.tyre_front.k_radial;
        assert_eq!(format!("{:?}", q.tyre_front), format!("{:?}", p0.tyre_front));
        assert!(t(&p, "tyre.front.pressure").desc.contains("radial rate only"));
        // The springs, at the spring.
        assert!((get(&p, "front.coil_spring_rate") - springs.0).abs() < 1.0, "{}", get(&p, "front.coil_spring_rate"));
        assert!((get(&p, "rear.coil_spring_rate") - springs.1).abs() < 1.0, "{}", get(&p, "rear.coil_spring_rate"));
        let units = (p.front_coilover.rate, p.rear_coilover.rate);
        let rear_lever = (units.1 / springs.1).sqrt();
        assert!((units.0 - springs.0 * lever * lever).abs() < 1e-6);
        (t(&p, "rear.coil_spring_rate").set)(&mut p, 30e3);
        assert!((get(&p, "rear.coil_spring_rate") - 30e3).abs() < 1e-6);
        assert!((p.rear_coilover.rate - units.1 * 30e3 / springs.1).abs() < 1e-6);
        (t(&p, "front.coil_spring_rate").set)(&mut p, 60e3);
        assert!((p.front_coilover.rate - units.0 * 60e3 / springs.0).abs() < 1e-6);
        validate(&p).unwrap();
        // The figures the texts give: the lever ratios and what the springs come to.
        assert!((lever - 0.61).abs() < 0.01 && (rear_lever - 0.77).abs() < 0.01);
        assert!((units.0 / 1e3 - 18.0).abs() < 0.5 && (units.1 / 1e3 - 14.7).abs() < 0.2);
        // Its own, in their order after the common ones, and how many it lists in all (the
        // drawer's rows), as `piera_tyre_pressures_and_set` pins the first four cars'.
        let own: Vec<&str> = k.game().rows.iter().map(|r| r.tunable().name).collect();
        assert_eq!(own, ["tyre.front.pressure", "tyre.rear.pressure", "front.coil_spring_rate", "rear.coil_spring_rate"]);
        let names: Vec<&str> = for_car(k, &p0).map(|(_, t)| t.name).collect();
        assert_eq!(names[names.len() - 4..], own[..], "its own come last");
        assert_eq!(for_car(k, &p0).count(), 103);
        for n in ["front.spring_rate", "rear.spring_rate", "rear.camber_deg", "rear.toe_in_deg", "tyre.front.radial_stiffness"] {
            assert!(!names.contains(&n), "{n} listed on la Paciosa");
        }
        for n in [
            "tyre.front.pressure",
            "tyre.rear.pressure",
            "front.coil_spring_rate",
            "rear.coil_spring_rate",
            "front.bump_damping",
            "rear.rebound_damping",
            "front.arb_rate",
            "brakes.bias",
            "front.camber_deg",
            "front.toe_in_deg",
            "driveline.ratio_4",
            "driveline.final_drive",
        ] {
            assert!(names.contains(&n), "{n} missing on la Paciosa: {names:?}");
        }
        assert!(!names.contains(&"driveline.ratio_5"));
        for other in CarKind::ALL {
            if other != k {
                let p = other.params();
                let names: Vec<&str> = for_car(other, &p).map(|(_, t)| t.name).collect();
                // (Listed only where a car's own file asks for the row.)
                let own: Vec<&str> = other.game().rows.iter().map(|r| r.tunable().name).collect();
                assert!(names.iter().all(|n| !n.contains("coil_spring_rate") || own.contains(n)), "{other:?}");
            }
        }
    }

    /// The minibus: its tyre pressures are the maker's (2.0 and 2.3 in the old gauge unit:
    /// 1.96 and 2.26 bar), a pressure sets the tyre's radial rate and nothing else (as its
    /// text says); its springs are listed by their torsion rates (the common coil spring
    /// rates, zero on it, and the perch offsets are not), they round-trip and the car
    /// still validates; the figures the texts give hold; its own come last and are on no
    /// other car.
    #[test]
    fn berta_tunables() {
        use crate::cars::CarKind;
        // The maker's 2.0 and 2.3 atmospheres of the old gauge unit (0.981 bar) and the springs' rates.
        let (front, rear) = (2.0 * 0.981, 2.3 * 0.981);
        let k = CarKind::Berta;
        let p0 = k.params();
        let mut p = p0.clone();
        let t = |p: &CarParams, n: &str| find_on(k, p, n).unwrap();
        let get = |p: &CarParams, n: &str| (t(p, n).get)(p);
        assert!((get(&p, "tyre.front.pressure") - front).abs() < 1e-9);
        assert!((get(&p, "tyre.rear.pressure") - rear).abs() < 1e-9);
        assert!(
            (front - 1.96f64).abs() < 0.005 && (rear - 2.26f64).abs() < 0.005
        );
        (t(&p, "tyre.rear.pressure").set)(&mut p, 2.7);
        assert!((get(&p, "tyre.rear.pressure") - 2.7).abs() < 1e-9);
        assert!((p.tyre_rear.k_radial - p0.tyre_rear.k_radial * 2.7 / rear).abs() < 1e-6);
        let mut q = p.clone();
        q.tyre_rear.k_radial = p0.tyre_rear.k_radial;
        assert_eq!(format!("{:?}", q.tyre_rear), format!("{:?}", p0.tyre_rear));
        assert!(t(&p, "tyre.front.pressure")
            .desc
            .contains("radial rate only"));
        // The torsion springs.
        let (front, rear) = (get(&p, "front.torsion_rate"), get(&p, "rear.torsion_rate"));
        assert_eq!(front, p0.front.twin_trailing_arm().unwrap().torsion_rate);
        assert_eq!(rear, p0.rear.swing_axle().unwrap().torsion_rate);
        assert!(
            (front - 1539.0).abs() < 1.0,
            "{}",
            front
        );
        assert!(
            (rear / 1e3 - 10.2).abs() < 0.1,
            "{}",
            rear
        );
        // (At the wheel, as the texts say: over the arm's length squared in front; behind,
        // over the plate's length squared and the wheel's motion ratio squared.)
        assert!((front / 0.28f64.powi(2) / 1e3 - 19.6).abs() < 0.1);
        assert!(
            (rear / 0.45f64.powi(2) / 1.28f64.powi(2) / 1e3 - 30.0).abs() < 1.5
        );
        (t(&p, "front.torsion_rate").set)(&mut p, 700.0);
        (t(&p, "rear.torsion_rate").set)(&mut p, 12e3);
        assert!(
            (get(&p, "front.torsion_rate") - 700.0).abs() < 1e-9
                && (get(&p, "rear.torsion_rate") - 12e3).abs() < 1e-9
        );
        assert_eq!(
            (p.front_coilover.rate, p.rear_coilover.rate),
            (p0.front_coilover.rate, p0.rear_coilover.rate)
        );
        validate(&p).unwrap();
        m7_physics::Car::new(p.clone());
        let own: Vec<&str> = k.game().rows.iter().map(|r| r.tunable().name).collect();
        assert_eq!(
            own,
            [
                "tyre.front.pressure",
                "tyre.rear.pressure",
                "front.torsion_rate",
                "rear.torsion_rate"
            ]
        );
        let names: Vec<&str> = for_car(k, &p0).map(|(_, t)| t.name).collect();
        println!("berta: {} tunables: {names:?}", names.len());
        assert_eq!(names[names.len() - 4..], own[..], "its own come last");
        assert_eq!(names.len(), 102);
        for n in [
            "front.spring_rate",
            "rear.spring_rate",
            "front.perch_offset",
            "rear.perch_offset",
            "tyre.front.radial_stiffness",
            "driveline.ratio_5",
        ] {
            assert!(!names.contains(&n), "{n} listed on the berta");
        }
        for n in [
            "front.bump_damping",
            "rear.rebound_damping",
            "brakes.bias",
            "driveline.ratio_4",
            "driveline.final_drive",
        ] {
            assert!(names.contains(&n), "{n} missing on the minibus: {names:?}");
        }
        for other in CarKind::ALL {
            if other != k {
                let p = other.params();
                assert!(
                    !for_car(other, &p).any(|(_, t)| t.name.contains("torsion_rate")),
                    "{other:?}"
                );
            }
        }
    }
}
