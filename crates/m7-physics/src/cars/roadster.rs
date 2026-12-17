//! The lightweight open-wheel roadster: tubular steel spaceframe with riveted aluminium
//! panels, double-wishbone front suspension, de Dion rear axle with the final drive on the
//! body, longitudinal 2.0 l four-cylinder in the front, five-speed gearbox, clutch-type
//! limited-slip differential.

use crate::axle::{Axle, DeDion, DoubleWishbone, Suspension};
use crate::driveline::{BrakeParams, DiffKind, DiffMount, DriveLayout, DrivelineParams, FinalDrive};
use crate::engine::EngineParams;
use crate::frame::{FrameDef, FrameParams, TubeKind};
use crate::params::{Aero, Body, BodyContact, CarParams, CoilOver, Rim, Steering};
use crate::tyre::TyreParams;
use nalgebra::Vector3;

/// The roadster (2.0 l engine) with a 75 kg driver.
pub fn params() -> CarParams {
    let v = Vector3::new;
    let wheelbase = 2.225;
    let track_front = 1.336;
    let track_rear = 1.316;
    let xf = wheelbase / 2.0;
    let xr = -wheelbase / 2.0;
    // Design wheel-centre height: tyre radius minus static deflection (~8 mm).
    let wc_y = 0.262;
    CarParams {
        max_step: 0.001,
        n_flex: 6,
        flex_cap_hz: 150.0,
        modal_damping: 0.03,
        gravity: 9.81,
        body: body(),
        frame_params: FrameParams::default(),
        wheelbase,
        track_front,
        track_rear,
        front: Axle {
            suspension: Suspension::DoubleWishbone(DoubleWishbone {
                wheel_centre: v(xf, wc_y, track_front / 2.0),
                lower_ball_joint: v(xf, 0.135, 0.590),
                upper_ball_joint: v(1.090, 0.395, 0.560),
                tie_rod_outer: v(1.230, 0.180, 0.600),
                lower_front_node: "LF".into(),
                lower_rear_node: "LR".into(),
                upper_front_node: "UF".into(),
                upper_rear_node: "UR".into(),
                rack_node: "RK".into(),
                tie_rod_inner_offset: v(0.0, -0.004, 0.120),
                coilover_node: "CT".into(),
                coilover_second: None,
                mass: 22.0,
                cg: v(xf, 0.255, 0.640),
                inertia: v(0.35, 0.35, 0.10),
            }),
            static_camber_deg: -1.7,
            static_toe_in_deg: 0.0,
            caster_adjust_deg: 0.0,
        },
        rear: Axle {
            suspension: Suspension::DeDion(DeDion {
                wheel_centre: v(xr, wc_y, track_rear / 2.0),
                a_frame_apex: v(-1.150, 0.170, 0.0),
                a_frame_node: "AB".into(),
                radius_arm_body: v(xr, 0.330, 0.560),
                radius_arm_node: "BM".into(),
                coilover_body: v(-1.135, 0.300, 0.530),
                coilover_node: "QT".into(),
                mass: 62.0,
                cg: v(-1.105, 0.255, 0.0),
                inertia: v(18.0, 18.5, 1.5),
            }),
            static_camber_deg: -0.6,
            static_toe_in_deg: 0.05,
            caster_adjust_deg: 0.0,
        },
        front_coilover: CoilOver {
            rate: 21_000.0,
            bump_damping: 2_000.0,
            rebound_damping: 3_800.0,
            bump_gap: 0.040,
            bump_rate: 150_000.0,
            droop_gap: 0.060,
            droop_rate: 300_000.0,
            perch_offset: 0.0,
        },
        rear_coilover: CoilOver {
            rate: 33_000.0,
            bump_damping: 1_800.0,
            rebound_damping: 3_300.0,
            bump_gap: 0.045,
            bump_rate: 150_000.0,
            droop_gap: 0.070,
            droop_rate: 300_000.0,
            perch_offset: 0.0,
        },
        front_arb: 4_000.0,
        rear_arb: 0.0,
        tyre_front: TyreParams::front(),
        tyre_rear: TyreParams::rear(),
        // 185/55R13: the carcass bottoms at about 85% of the section height.
        rim: Rim { bottoming: 0.085, k: 1.0e6, c: 3.0e3, mu: 0.5, max: 50.0e3 },
        engine: EngineParams::i4_2000(),
        drive: DriveLayout {
            crank_axis: -Vector3::x(),
            engine_mounts: ["EM_r", "EM_l", "TT_r", "TT_l", "LR_r", "LR_l"].map(String::from).to_vec(),
            driven_axle: 1,
            drive: FinalDrive { diff: DiffKind::ClutchLsd, mount: DiffMount::Body(["D1_r", "D1_l", "D2_r", "D2_l"].map(String::from).to_vec()) },
            transfer: None,
        },
        driveline: driveline(),
        brakes: brakes(),
        aero: Aero {
            rho: 1.225,
            cda: 0.92,
            cla_front: 0.10,
            cla_rear: 0.05,
            centre_of_pressure: v(0.0, 0.45, 0.0),
        },
        steering: Steering { rack_travel: 0.050, rack_per_rad: 0.0088, tau: 0.02 },
        cross_weight: 0.5,
        start_gear: 1,
        settle_time: 3.0,
    }
}

/// Spaceframe, twist reference nodes and body contact points.
pub fn body() -> Body {
    Body {
        frame: frame(),
        twist_nodes: ["CT".into(), "QT".into()],
        contact: BodyContact {
            // Lowest frame nodes (bottom rails, nose, diff mounts) and the sump/bellhousing,
            // which hangs about 35 mm below the bottom rails; and the upper frame (front and
            // scuttle tops, cockpit top rails, roll hoop, rear tops), on which a car on its
            // side or roof rests (without them it would sink to its wheels).
            points: [
                ("NB", 0.0), ("LF", 0.0), ("EB", 0.0), ("SB", 0.0), ("CB", 0.0), ("BB", 0.0), ("AB", 0.0),
                ("TF", -0.035), ("MB", 0.0), ("D1", -0.04),
                ("CT", 0.0), ("SH", 0.0), ("ST", 0.0), ("CU", 0.0), ("BT", 0.0), ("HT", 0.0), ("QT", 0.0), ("ZT", 0.0),
            ]
            .map(|(n, dy)| (n.to_string(), dy))
            .to_vec(),
            // No points on the outer skin. Measured from our mesh (`car_view::body_mesh`,
            // over 3000 directions the skin vertex furthest past these points and the
            // tyres): the nose cone's tip stands 34.5 cm past them, the bodywork's top
            // corner over the front suspension 20.4 cm, the tail 16.4 cm, the rear wings
            // 16.2 cm on the car's side. Points at the first two were tried: each touches
            // the ground in the regression's tumble and changes the roadster's trace,
            // which must not change.
            skin: Vec::new(),
            k: 3.0e5,
            c: 3.0e3,
            mu: 0.5,
            v0: 0.05,
            // Without the limit a tumbling car landing on a few nodes put 300 kN into the
            // linear modal frame: 77 deg of frame twist, the suspension pickups carried with
            // it and the linkage driven past its kinematic limit with the coil-overs barely
            // moved.
            max: 20.0e3,
        },
    }
}

pub fn driveline() -> DrivelineParams {
    DrivelineParams {
        ratios: vec![3.136, 1.888, 1.330, 1.000, 0.814],
        reverse: 3.2,
        final_drive: 3.92,
        efficiency_indirect: 0.92,
        efficiency_direct: 0.95,
        direct_gear: Some(4),
        spin_loss: 0.04,
        clutch_capacity: 300.0,
        auto_clutch: true,
        launch_bite_rpm: 1300.0,
        launch_full_rpm: 3200.0,
        drive_lo_rpm: 1000.0,
        drive_hi_rpm: 1500.0,
        sync_rpm: 100.0,
        takeup_slip_rpm: 1500.0,
        lsd_preload: 25.0,
        lsd_ramp: 0.10,
        lsd_ramp_coast: 0.10,
        lsd_viscous: 0.0,
        lsd_viscous_max: 300.0,
        constraint_tau: 0.004,
        upshift_cut: 0.15,
        downshift_neutral: 0.08,
        engage_time: 0.20,
        auto_blip: true,
        upshift_sync_cut: 0.5,
        wheel_inertia_front: 0.55,
        wheel_inertia_rear: 0.75,
        crash_box: None,
    }
}

pub fn brakes() -> BrakeParams {
    // Front share of total brake torque: 2·front/(2·front + 2·rear) = 0.62.
    BrakeParams { front_max: 1100.0, rear_max: 674.0, handbrake_max: 900.0, handbrake_axle: 1 }
}

/// The hand-authored spaceframe with its lumped masses (engine, driver, fuel, body).
pub fn frame() -> FrameDef {
    use TubeKind::{Main as M, Secondary as S};
    let mut f = FrameDef::default();
    // ---- Nodes (right side; mirrored) -------------------------------------------
    // Nose frame.
    f.node("NB", 1.450, 0.140, 0.225); // nose bottom
    f.node("NT", 1.450, 0.400, 0.200); // nose top
    // Front suspension bay: wishbone pivots are frame nodes.
    f.node("LF", 1.250, 0.130, 0.225); // lower wishbone front pivot
    f.node("UF", 1.205, 0.370, 0.270); // upper wishbone front pivot
    f.node("RK", 1.230, 0.175, 0.140); // steering rack mount
    f.node("LR", 0.975, 0.130, 0.245); // lower wishbone rear pivot
    f.node("UR", 0.985, 0.370, 0.280); // upper wishbone rear pivot
    f.node("CT", 1.095, 0.500, 0.380); // front coil-over top mount
    // Engine bay.
    f.node("EB", 0.700, 0.120, 0.330); // bottom rail
    f.node("EM", 0.700, 0.290, 0.330); // engine mount
    f.node("ET", 0.700, 0.480, 0.330); // top rail
    // Footwell / scuttle station.
    f.node("SB", 0.300, 0.120, 0.480);
    f.node("SM", 0.300, 0.330, 0.490);
    f.node("ST", 0.300, 0.560, 0.490);
    f.node("SH", 0.300, 0.670, 0.250); // scuttle hoop
    f.node("TF", 0.300, 0.120, 0.120); // tunnel front bottom
    f.node("TT", 0.300, 0.420, 0.110); // tunnel front top (gearbox mount)
    f.node("SC", 0.300, 0.700, 0.000); // scuttle hoop centre
    // Cockpit.
    f.node("CB", -0.230, 0.120, 0.500);
    f.node("CU", -0.230, 0.560, 0.500);
    f.node("MB", -0.230, 0.120, 0.120); // tunnel mid bottom
    f.node("MT", -0.230, 0.400, 0.110); // tunnel mid top
    // Rear bulkhead.
    f.node("BB", -0.750, 0.120, 0.500);
    f.node("BM", -0.750, 0.320, 0.500); // radius arm front pivot
    f.node("BT", -0.750, 0.580, 0.500);
    f.node("AB", -0.750, 0.120, 0.150); // A-frame front pivot
    f.node("AT", -0.750, 0.420, 0.130);
    f.node("BC", -0.750, 0.580, 0.000); // rear bulkhead top centre
    // Roll hoop.
    f.node("HT", -0.800, 1.050, 0.400);
    // Rear suspension bay.
    f.node("QB", -1.120, 0.180, 0.430);
    f.node("QT", -1.120, 0.600, 0.460); // rear coil-over top mount
    f.node("D1", -0.950, 0.180, 0.150); // diff mount front
    f.node("D2", -1.250, 0.360, 0.150); // diff mount rear
    f.node("ZB", -1.250, 0.200, 0.430); // rear end bottom
    f.node("ZT", -1.250, 0.560, 0.430); // rear end top

    // ---- Members ---------------------------------------------------------------
    // Nose.
    f.tube("NB", "NT", S);
    f.tube("NB", "LF", M);
    f.tube("NT", "UF", M);
    f.tube("NB", "UF", S);
    f.cross("NB", "NB", M);
    f.cross("NT", "NT", S);
    // Front suspension bay.
    f.tube("LF", "UF", S);
    f.tube("LF", "LR", M);
    f.tube("UF", "UR", M);
    f.tube("LR", "UR", S);
    f.tube("LF", "UR", S);
    f.tube("UF", "CT", S);
    f.tube("UR", "CT", S);
    f.tube("RK", "LF", S);
    f.tube("RK", "NB", S);
    f.cross("RK", "RK", S);
    f.cross("UF", "UF", S);
    f.cross("LR", "LR", M);
    f.cross("CT", "CT", S);
    // Engine bay.
    f.tube("LR", "EB", M);
    f.tube("UR", "ET", M);
    f.tube("EB", "EM", S);
    f.tube("EM", "ET", S);
    f.tube("LR", "EM", S);
    f.tube("UR", "EM", S);
    f.tube("CT", "ET", S);
    // Footwell to scuttle.
    f.tube("EB", "SB", M);
    f.tube("ET", "ST", M);
    f.tube("EM", "SM", S);
    f.tube("SB", "SM", S);
    f.tube("SM", "ST", S);
    f.tube("EB", "SM", S);
    f.tube("EM", "ST", S);
    f.tube("EB", "TF", S);
    f.tube("ET", "TT", S);
    // Scuttle station.
    f.tube("SB", "TF", M);
    f.tube("TF", "TT", S);
    f.tube("ST", "SH", S);
    f.tube("SH", "SC", S);
    f.tube("SH", "TT", S);
    f.cross("TF", "TF", M);
    f.cross("TT", "TT", S);
    // Cockpit sides.
    f.tube("SB", "CB", M);
    f.tube("CB", "BB", M);
    f.tube("ST", "CU", M);
    f.tube("CU", "BT", M);
    f.tube("CB", "CU", S);
    // Transmission tunnel.
    f.tube("TF", "MB", M);
    f.tube("MB", "AB", M);
    f.tube("TT", "MT", S);
    f.tube("MT", "AT", S);
    f.tube("MB", "MT", S);
    f.tube("TF", "MT", S);
    f.tube("MB", "AT", S);
    f.tube("CB", "MB", S);
    // Rear bulkhead.
    f.tube("BB", "BM", M);
    f.tube("BM", "BT", M);
    f.tube("BB", "AB", M);
    f.tube("AB", "AT", S);
    f.tube("BT", "BC", M);
    f.tube("BM", "AT", S);
    f.tube("AT", "BC", S);
    f.cross("AB", "AB", M);
    // Roll hoop.
    f.tube("BT", "HT", M);
    f.cross("HT", "HT", M);
    f.tube("HT", "QT", S);
    // Rear suspension bay.
    f.tube("BB", "QB", M);
    f.tube("BT", "QT", M);
    f.tube("BM", "QB", S);
    f.tube("BM", "QT", S);
    f.tube("QB", "QT", S);
    f.tube("QB", "ZB", M);
    f.tube("QT", "ZT", M);
    f.tube("ZB", "ZT", S);
    f.tube("QB", "ZT", S);
    f.tube("AB", "D1", S);
    f.tube("D1", "QB", S);
    f.tube("D2", "ZB", S);
    f.tube("D2", "ZT", S);
    f.tube("D1", "D2", S);
    f.tube("AT", "D2", S);
    f.tube("AB", "QB", S);
    f.cross("D1", "D1", S);
    f.cross("D2", "D2", S);
    f.cross("ZB", "ZB", M);
    f.cross("ZT", "ZT", M);
    f.cross("QT", "QT", S);

    // ---- Riveted aluminium panels -------------------------------------------------
    f.panel(["SB", "CB", "CU", "ST"]); // cockpit side, front
    f.panel(["CB", "BB", "BT", "CU"]); // cockpit side, rear
    f.panel(["SB", "TF", "MB", "CB"]); // floor, front
    f.panel(["CB", "MB", "AB", "BB"]); // floor, rear
    f.panel(["TF", "MB", "MT", "TT"]); // tunnel side, front
    f.panel(["MB", "AB", "AT", "MT"]); // tunnel side, rear
    f.panel(["BM", "AT", "BC", "BT"]); // rear bulkhead, upper
    f.panel(["EB", "SB", "SM", "EM"]); // footwell outer side
    f.panel(["BB", "QB", "QT", "BT"]); // rear side, front
    f.panel(["QB", "ZB", "ZT", "QT"]); // rear side, rear

    // ---- Lumped masses (kg) ------------------------------------------------------
    // Engine + gearbox (130 kg) on engine mounts, gearbox/tunnel mount and front of sump.
    f.mass_sym("EM", 56.0, "engine");
    f.mass_sym("ET", 30.0, "engine (head, cams, inlet)");
    f.mass_sym("TT", 36.0, "gearbox");
    f.mass_sym("LR", 8.0, "engine front");
    // Driver (75 kg), right-hand drive: seat between the right side and the tunnel.
    for (n, kg) in [("CB_r", 6.0), ("MB_r", 6.0), ("BB_r", 6.0), ("AB_r", 6.0), ("BM_r", 12.0),
        ("AT_r", 12.0), ("BT_r", 10.0), ("CU_r", 9.0), ("MT_r", 4.0), ("HT_r", 4.0)]
    {
        f.mass_at(n, kg, "driver");
    }
    f.mass_sym("D1", 12.0, "differential");
    f.mass_sym("D2", 13.0, "differential");
    f.mass_sym("QB", 8.0, "fuel");
    f.mass_sym("ZB", 8.0, "fuel");
    f.mass_sym("QT", 5.0, "fuel");
    f.mass_sym("ZT", 5.0, "fuel");
    f.mass_sym("ZT", 10.0, "battery");
    f.mass_sym("NB", 6.0, "radiator");
    f.mass_sym("NT", 6.0, "radiator");
    // Body, trim and ancillaries.
    f.mass_sym("NT", 8.0, "nose cone, lights");
    f.mass_sym("CT", 8.0, "front wings, bonnet");
    f.mass_sym("ET", 12.0, "bonnet, intake, ancillaries");
    f.mass_sym("EB", 8.0, "exhaust manifold, alternator");
    f.mass_sym("SH", 14.0, "dash, instruments, screen");
    f.mass_sym("ST", 14.0, "screen frame, wiring");
    f.mass_sym("SM", 8.0, "pedal box, master cylinders");
    f.mass_sym("TF", 6.0, "propshaft, gear linkage");
    f.mass_sym("CB", 8.0, "seats, exhaust");
    f.mass_sym("BB", 12.0, "seats, harness");
    f.mass_sym("CU", 10.0, "side screens, trim");
    f.mass_sym("BT", 12.0, "hood, trim");
    f.mass_sym("HT", 8.0, "roll-bar padding, belts");
    f.mass_sym("QT", 18.0, "rear wings, lights");
    f.mass_sym("ZT", 22.0, "rear body, spare");
    f.mass_sym("D2", 8.0, "half-shafts (inboard)");
    f.mass_sym("SM", 6.0, "exhaust silencer");
    f.mass_sym("UF", 4.0, "coolant header, horns, brake lines");
    f.mass_sym("NT", 2.0, "number plate, grille");
    f.mass_sym("ET", 6.0, "air box, wiring loom");
    f.mass_sym("LR", 2.0, "oil and coolant pipework");
    f
}
