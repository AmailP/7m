//! Paving of ours in a set of bricks, from its places' file to the wheels: a street runs into it, a car drives onto it,
//! a challenge's start box stands on it.

use crate::controls::shaping::RawInput;
use crate::made::{cell, middle};
use crate::region_ground::tests::{boxed, file};
use crate::region_trees::tests::put;
use crate::road_bricks_tests::{in_world, off_asphalt};
use crate::world_bricks::BRICK_LEVEL;
use crate::world_folders::{bare, set_of, write_areas};
use m7_osm_format::{key, way, Brick, Kind, Stretch, Water};
use m7_physics::nalgebra::Vector3;
use m7_scene::s2cell::{xyz_of_latlon, Cell};
use m7_scene::Surface;
use std::path::PathBuf;

/// A set with a street from the west that ends at the made-up brick's middle, on level ground, and with `yard` a yard of
/// asphalt there, 60 m by 30 m.
fn set(name: &str, yard: bool) -> PathBuf {
    set_with(name, yard, Vec::new())
}

/// The same with these lakes.
fn set_with(name: &str, yard: bool, waters: Vec<Water>) -> PathBuf {
    let m = middle(cell());
    let map = Brick { roads: vec![crate::made::road([m[0] - 200.0, m[1]], 200)], waters, ..Default::default() };
    let root = set_of(name, map, crate::made::ground(cell(), |_| Some(30.0), |_| 0.0, |_| None));
    if yard {
        put(&root, &[("ours/yard.ron", file(&[("a yard", "ground: Paved(Asphalt)", boxed([-10.0, -15.0], [50.0, 15.0]))]))]);
    }
    root
}

/// The file's yard is in the brick's scene, near and from far, and in a set without the file it is not.
#[test]
fn a_set_has_the_yard_its_file_gives_it() {
    use m7_scene::Cover;
    let m = middle(cell());
    for yard in [true, false] {
        let root = set(if yard { "yard" } else { "no-yard" }, yard);
        let b = crate::world_bricks::Bricks::open_uncached(&root).unwrap();
        let full = b.full(cell()).unwrap();
        assert_eq!(full.scene.cover.at(m[0] + 30.0, m[1] + 5.0) == Cover::Paved, yard);
        let t = m7_scene::SceneTerrain::new(&full.scene);
        assert_eq!(t.surface(m[0] + 30.0, m[1] + 8.0).0 == Surface::Asphalt, yard);
        let far = &b.two.coarse(cell()).unwrap().unwrap().cover;
        let paved = far.h.iter().filter(|v| **v == Cover::Paved as u8 as f32).count();
        assert!(if yard { (2..=10).contains(&paved) } else { paved == 0 }, "{paved} nodes");
        std::fs::remove_dir_all(&root).unwrap();
    }
}

/// A yard that lies over a lake's shore is not laid at all, on its dry part neither.
#[test]
fn a_yard_over_a_lake_is_left_out() {
    let m = middle(cell());
    let lake = Water { id: 5, rings: vec![crate::made::ring([m[0] + 30.0, m[1] - 40.0], [m[0] + 90.0, m[1] + 40.0])], ..Default::default() };
    let root = set_with("yard-lake", true, vec![lake]);
    let b = crate::world_bricks::Bricks::open_uncached(&root).unwrap();
    let scene = b.full(cell()).unwrap().scene.clone();
    let t = m7_scene::SceneTerrain::new(&scene);
    for x in [10.0, 25.0, 40.0] {
        assert!(matches!(t.surface(m[0] + x, m[1] + 8.0).0, Surface::Ground(c) if c != m7_scene::Cover::Paved), "{x} m east");
    }
    std::fs::remove_dir_all(&root).unwrap();
}

/// La Scheggia comes from the street onto the yard at 30 km/h: her wheels stay on the ground, and what they meet there is
/// asphalt, with its grip.
#[test]
fn a_car_drives_from_the_street_onto_a_yard() {
    const V: f64 = 30.0 / 3.6;
    let root = set("yard-drive", true);
    let mut sim = in_world(&root, None);
    let m = middle(cell());
    sim.cars[0].car = m7_physics::Car::new(crate::road_eval::road_setup());
    sim.cars[0].car.set_terrain(sim.terrain.clone());
    let w = sim.world.clone().unwrap();
    assert!(w.read_round(m, &mut sim.layout), "no ground there");
    sim.teleport_level(0, [m[0] - 60.0, m[1] + 1.5], 0.0, 30.0);
    for _ in 0..400 {
        sim.tick(&RawInput { brake: 1.0, direct_pedals: true, direct_steer: true, ..Default::default() });
    }
    sim.cars[0].car.set_motion(Vector3::new(V, 0.0, 0.0), Vector3::zeros());
    let (faults, mut on, mut light, mut last) = (sim.cars[0].faults, 0, 0, 0u64);
    for tick in 0u64..40_000 {
        let tl = *sim.cars[0].car.telemetry();
        let cg = sim.cars[0].car.cg_position();
        if cg.x > m[0] + 40.0 {
            break;
        }
        // (on along the street's lane: back to it by how far off it is and how it is turned)
        let f = sim.cars[0].car.chassis_pose().rotation * Vector3::x();
        let e = V - tl.speed;
        let steer = (-0.05 * (cg.z - m[1] - 1.5) - 0.8 * f.z).clamp(-0.3, 0.3);
        if tick >= last + 1000 && (tl.gear <= 0 || tl.rpm > 5000.0 && tl.gear < 3) {
            sim.cars[0].queue_shift(true);
            last = tick;
        }
        sim.tick(&RawInput { steer, throttle: (0.2 + 0.25 * e).clamp(0.0, 1.0), brake: (-0.25 * e - 0.2).clamp(0.0, 1.0), direct_pedals: true, direct_steer: true, ..Default::default() });
        for k in &sim.cars[0].car.telemetry().wheels {
            let p = [k.contact.x, k.contact.y, k.contact.z];
            // (all of it past the street's last point and within the yard)
            if p[0] > m[0] + 1.0 {
                on += 1;
                light += usize::from(k.fz <= 0.0);
                let felt = w.terrain.tile_at(p[0], p[2]).expect("a tile").terrain.surface_near(p[0], p[2], p[1]).0;
                assert_eq!(felt, Surface::Asphalt, "{p:?}");
                assert!((sim.terrain.mu_near(p[0], p[2], p[1]) - Surface::Asphalt.mu()).abs() < 1e-9);
                assert!((k.terrain_height - 30.0).abs() < 0.05, "{} m at {p:?}", k.terrain_height);
            }
        }
    }
    let at = sim.cars[0].car.cg_position();
    assert!(at.x > m[0] + 40.0, "she came to {:.1} m", at.x - m[0]);
    assert!((at.z - m[1] - 1.5).abs() < 1.0 && sim.cars[0].faults == faults, "{:.2} m off", at.z - m[1] - 1.5);
    println!("{on} wheels' ticks on the yard, {light} of them without load");
    assert!(on > 10_000 && light == 0, "{light} of {on} in the air");
    std::fs::remove_dir_all(&root).unwrap();
}

/// A challenge's start box on a yard passes the rule for start boxes, which it does not without; and no vehicle is parked at
/// it. (At a real start's place, since the marks of the game's own challenges alone keep vehicles off.)
#[test]
fn a_start_box_stands_on_a_yard() {
    let list = crate::challenge_list::list();
    let [lat, lon] = list.iter().find(|e| e.on_earth()).expect("a start on the earth").start.at;
    let c = Cell::of_latlon(lat, lon, BRICK_LEVEL);
    let f = m7_open_format::frame_of(c);
    let m = f.local_of(xyz_of_latlon(lat, lon));
    let mut street = crate::made::through(1, &(-15..=15).map(|i| [m[0] + 20.0 * i as f64, m[1] + 14.0]).collect::<Vec<_>>());
    street.ways = vec![Stretch { from: 0, id: 1, kind: way::RESIDENTIAL, tags: crate::made::tags(&[(key::WIDTH, 700)]) }];
    let corner = |x: f64, z: f64| m7_scene::s2cell::latlon_of_xyz(f.xyz(m[0] + x, m[1] + z)).map(|v| format!("{v:.9}")).join(", ");
    let ring = format!("[({}), ({}), ({}), ({})]", corner(-8.0, -8.0), corner(8.0, -8.0), corner(8.0, 12.0), corner(-8.0, 12.0));
    for yard in [true, false] {
        let mut own = bare(c, 40);
        own.0[0] = Brick { roads: vec![street.clone()], ..Default::default() }.object(Kind::Map, c);
        let root = std::env::temp_dir().join(format!("7m-yard-start-{yard}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        write_areas([own], &root);
        if yard {
            put(&root, &[("ours/yard.ron", file(&[("a forecourt", "ground: Paved(Asphalt)", ring.clone())]))]);
        }
        let mut sim = in_world(&root, None);
        let w = sim.world.clone().unwrap();
        let b = crate::world_bricks::of(&w.root, c).unwrap();
        let near = |s: &crate::challenge_list::Marks| (s.box_at[0] - m[0]).hypot(s.box_at[1] - m[1]) < 1.0;
        let start = crate::challenge_list::marks_in(b.cell, &b.frame).into_iter().find(near).expect("its marks");
        assert!(w.read_round(m, &mut sim.layout), "no ground there");
        assert_eq!(off_asphalt(&w, (start.box_at, start.box_yaw)).is_empty(), yard);
        assert!(b.full(c).unwrap().parked.iter().all(|p| crate::parking::clear_of_start(p, &start)));
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// The made-up area in the game (`tools/test-made-up-area.sh` bakes it): where its street north of the crossing ends lies the
/// yard its file gives it, asphalt all over, and in the set without overrides it is no such thing.
#[test]
#[ignore = "reads the made-up area's bricks: M7_MADE_UP and M7_MADE_UP_PLAIN"]
fn the_made_up_village_has_its_yard() {
    let area = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/made-up-area/expected.json");
    let want: serde_json::Value = serde_json::from_slice(&std::fs::read(area).unwrap()).unwrap();
    let at = |k: &str| [0, 1].map(|n| want["yard"][k][n].as_f64().unwrap());
    let (sw, ne) = (at("south_west"), at("north_east"));
    for (set, there) in [("M7_MADE_UP", true), ("M7_MADE_UP_PLAIN", false)] {
        let root = PathBuf::from(std::env::var(set).expect(set));
        let mut asphalt = 0;
        for (i, k) in (1..12).flat_map(|i| (1..12).map(move |k| (i, k))) {
            let p = [sw[0] + (ne[0] - sw[0]) * k as f64 / 12.0, sw[1] + (ne[1] - sw[1]) * i as f64 / 12.0];
            let c = Cell::of_latlon(p[0], p[1], BRICK_LEVEL);
            let b = crate::world_bricks::of(&root, c).unwrap();
            let q = b.frame.local_of(xyz_of_latlon(p[0], p[1]));
            let t = m7_scene::SceneTerrain::new(&b.full(c).unwrap().scene);
            asphalt += usize::from(matches!(t.surface(q[0], q[1]).0, Surface::Asphalt | Surface::Paint));
        }
        // (without it the street alone, 5 m of the 32)
        assert!(if there { asphalt == 121 } else { asphalt < 40 }, "{set}: {asphalt} of 121 places are asphalt");
    }
}
