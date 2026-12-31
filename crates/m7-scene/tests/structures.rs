//! Bridges and tunnels on a synthetic scene: a straight flat road at y = 0 through a 20 m
//! hill (tunnel, s 100-200 m) and over a 15 m deep valley (bridge, s 300-350 m).

use m7_physics::nalgebra::Vector3;
use m7_physics::{Car, CarFile, Controls, Terrain};
use m7_scene::format::*;
use m7_scene::SceneTerrain;
use std::sync::Arc;

const DT: f64 = 0.001;

fn scene() -> Scene {
    let (nx, nz, cell) = (301usize, 101usize, 2.0);
    let (x0, z0) = (-50.0, -100.0);
    let mut h = vec![0f32; nx * nz];
    for k in 0..nz {
        for i in 0..nx {
            let x = x0 + i as f64 * cell;
            let hill = if (110.0..=190.0).contains(&x) { 20.0 } else if (100.0..110.0).contains(&x) { 20.0 * (x - 100.0) / 10.0 } else if (190.0..=200.0).contains(&x) { 20.0 * (200.0 - x) / 10.0 } else { 0.0 };
            let valley = if (305.0..=345.0).contains(&x) { -15.0 } else if (300.0..305.0).contains(&x) { -15.0 * (x - 300.0) / 5.0 } else if (345.0..=350.0).contains(&x) { -15.0 * (350.0 - x) / 5.0 } else { 0.0 };
            h[k * nx + i] = (hill + valley) as f32;
        }
    }
    let samples: Vec<RoadSample> = (0..=500)
        .map(|i| RoadSample {
            s: i as f64,
            p: [i as f64, 0.0],
            n: [0.0, 1.0],
            y: 0.0,
            dy: 0.0,
            hw: [3.5, 3.5],
            verge: 1.0,
            crown: 0.025,
            slope: 0.0,
            median: 0.0,
            flags: 0,
            ..Default::default()
        })
        .collect();
    Scene {
        name: "synthetic".into(),
        title: "structures test".into(),
        attribution: vec![],
        notes: vec![],
        zone: 33,
        origin_utm: [0.0, 0.0],
        origin_latlon: [0.0, 0.0],
        start: [10.0, 1.5, 0.0],
        sea_level: -100.0,
        waters: Vec::new(),
        water: Default::default(),
        grid: Grid::dense(x0, z0, cell, nx, nz, h),
        cover: CoverGrid::dense(x0, z0, 4.0, 151, 51, vec![Cover::Grass as u8; 151 * 51]),
        roads: vec![Road { name: "test".into(), kind: RoadKind::Main, motorway: false, osm: vec![], lanes: 2, oneway: false, arrows: true, samples }],
        rails: vec![],
        barriers: vec![],
        railway: vec![],
        minor: vec![],
        trees: vec![],
        structures: vec![
            Structure { kind: StructKind::Tunnel, road: 0, s: [100.0, 200.0], half: [4.5, 4.5], height: 5.0, piers: vec![], name: "t".into() },
            Structure { kind: StructKind::Bridge, road: 0, s: [300.0, 350.0], half: [4.1, 4.1], height: 1.0, piers: vec![325.0], name: "b".into() },
        ],
        patches: vec![],
        islands: vec![],
        paint: vec![],
        buildings: vec![],
        walls: vec![],
        props: vec![],
        scenery: vec![],
        places: vec![],
        panorama: Default::default(),
        rough: RoughSpec { seed: 1, gd0: 0.0, patches_per_km: 0.0 },
        world: Default::default(),
    }
}

fn terrain() -> Arc<SceneTerrain> {
    let t = Arc::new(SceneTerrain::new(&scene()));
    t.set_roughness(0.0);
    t
}

#[test]
fn levels_in_tunnel_and_on_bridge() {
    let t = terrain();
    // Tunnel: the floor for anything in the bore, the hill for anything on it.
    assert!(t.height_near(150.0, 1.0, 0.5).abs() < 0.05);
    assert!((t.height_near(150.0, 1.0, 20.5) - 20.0).abs() < 0.05);
    assert!((t.height(150.0, 1.0) - 20.0).abs() < 0.05);
    // The portal face: the ground over the bore is at least bore height + 0.5 above the floor.
    assert!(t.ground_at(100.5, 0.0) > 5.4, "portal {}", t.ground_at(100.5, 0.0));
    // Bridge: the deck for anything on it, the valley for anything below or beside it.
    assert!(t.height_near(325.0, 1.0, 0.5).abs() < 0.05);
    assert!((t.height_near(325.0, 1.0, -14.0) + 15.0).abs() < 0.05);
    assert!((t.height_near(325.0, 8.0, 0.5) + 15.0).abs() < 0.05, "beside the deck: {}", t.height_near(325.0, 8.0, 0.5));
    assert!(t.ground_at(301.0, 0.0) < -1.1, "abutment: ground {} under the deck end", t.ground_at(301.0, 0.0));
    assert!(t.level_at(325.0, 0.0).is_some() && t.level_at(325.0, 8.0).is_none());
}

/// In a tunnel laid in setts the stones are drawn where the tyres meet them: a corner's place runs on along the street
/// from mouth to mouth, in the bore's second half too.
#[test]
fn setts_run_on_through_a_tunnel() {
    let mut s = scene();
    s.roads[0].samples.iter_mut().for_each(|q| q.surf = surf::STONE);
    let t = SceneTerrain::new(&s);
    for x in [98.0, 110.0, 149.0, 151.0, 175.5, 199.0, 202.0] {
        let felt = t.sett_place(x, 1.0, 0.3).expect("stone");
        let drawn = t.sett_place_on(0, x, 1.0, x);
        assert!((0..2).all(|i| (felt[i] - drawn[i]).abs() < 1e-9 && (felt[i] - [1.0, x][i]).abs() < 1e-9), "at {x}: {felt:?} {drawn:?}");
    }
}

/// Drive the whole road at ~50 km/h: through the bore on its floor, over the deck.
#[test]
fn drive_through_tunnel_and_over_bridge() {
    let t = terrain();
    let mut car = Car::new(CarFile::of_the_repository("scheggia").params());
    let dt: Arc<dyn Terrain> = t.clone();
    car.set_terrain(dt);
    car.reset_near(Vector3::new(5.0, 0.0, 1.8), 0.0, 0.3);
    let (mut lo, mut hi, mut under) = (f64::INFINITY, f64::NEG_INFINITY, 0.0f64);
    while car.cg_position().x < 480.0 {
        let v = car.telemetry().speed;
        let e = 50.0 / 3.6 - v;
        let z = car.cg_position().z;
        let c = Controls { throttle: (0.2 + 0.3 * e).clamp(0.0, 1.0), steer: (-(z - 1.8) * 0.05).clamp(-0.3, 0.3), ..Default::default() };
        car.step(DT, &c);
        if car.time() > 2.0 {
            let y = car.cg_position().y;
            lo = lo.min(y);
            hi = hi.max(y);
            under = under.max(car.telemetry().underbody_force);
        }
        assert!(car.time() < 120.0, "stuck at x = {:.1}", car.cg_position().x);
    }
    println!("through tunnel and over bridge: cg height {lo:.2} .. {hi:.2} m, underbody {under:.0} N");
    assert!(lo > 0.1 && hi < 1.0, "cg {lo} .. {hi}");
    assert!(under < 1.0);
}

/// Rolling off the side of the deck: the car falls to the valley floor.
#[test]
fn falling_off_the_bridge() {
    let t = terrain();
    let mut car = Car::new(CarFile::of_the_repository("scheggia").params());
    let dt: Arc<dyn Terrain> = t.clone();
    car.set_terrain(dt);
    // On the deck, facing across it (+z), rolling towards the edge.
    car.reset_near(Vector3::new(325.0, 0.0, 0.0), -1.5, 0.3);
    let mut max_y = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    for i in 0..6000 {
        let c = Controls { throttle: if i < 2500 { 0.5 } else { 0.0 }, ..Default::default() };
        car.step(DT, &c);
        if i > 500 {
            max_y = max_y.max(car.cg_position().y);
        }
        min_y = min_y.min(car.cg_position().y);
    }
    let p = car.cg_position();
    println!("off the deck: cg at ({:.1}, {:.2}, {:.1}), lowest cg y {min_y:.2}", p.x, p.y, p.z);
    assert!(p.z.abs() > 4.5, "still on the deck: z = {}", p.z);
    // The car tumbles and bounces along the valley floor after landing, so check the lowest
    // point reached rather than where the (chaotic) tumble happens to be at the end.
    assert!(min_y < -13.5, "did not fall to the valley: lowest y = {min_y}");
    assert!(p.y < -10.0, "back above the valley: y = {}", p.y);
}

#[test]
fn no_nan_anywhere() {
    let t = terrain();
    for i in 0..2000 {
        for k in 0..200 {
            let (x, z) = (-40.0 + i as f64 * 0.29, -40.0 + k as f64 * 0.41);
            for y in [-20.0, 0.3, 30.0] {
                assert!(t.height_near(x, z, y).is_finite() && t.mu_near(x, z, y).is_finite(), "NaN at ({x}, {z}, {y})");
            }
        }
    }
}

/// Rolling off the deck exactly across it (yaw -90 deg), the car lands on its side on the
/// valley floor 15 m below. A rear tyre then pulled the de Dion in droop to its kinematic
/// limit (the linear droop stop gave way), the suspension pose solve lost its solution and
/// the state went to NaN about 0.3 s after the landing (first seen as a NaN clamp bound in
/// the driveline solve, which was only downstream). Regression test for the progressive
/// droop stop.
#[test]
fn hard_landing_after_falling_off_the_bridge() {
    let t = terrain();
    let mut car = Car::new(CarFile::of_the_repository("scheggia").params());
    let dt: Arc<dyn Terrain> = t.clone();
    car.set_terrain(dt);
    car.reset_near(Vector3::new(325.0, 0.0, 0.0), -std::f64::consts::FRAC_PI_2, 0.3);
    for i in 0..6000 {
        car.step(DT, &Controls { throttle: if i < 2500 { 0.5 } else { 0.0 }, ..Default::default() });
        assert!(car.state().iter().all(|v| v.is_finite()), "NaN at step {i}");
    }
}

