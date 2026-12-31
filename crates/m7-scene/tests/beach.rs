//! Cars on a dry beach (`Surface::ground`: a layer of dry sand over firm sand, `BEACH_DRY`):
//! every car there is pulls away from rest, on the flat, up 5 % and up 10 %, and again out of
//! the holes its wheels dig while it is held and they spin for five seconds (no deeper than
//! the 5 cm, which is the point: held on sand without a bottom they dig past 10 cm). La Scheggia
//! alone does not get up the 10 % (`HARDLY_UP_10`). Prints its
//! numbers (`-- --nocapture`).

use m7_physics::nalgebra::{UnitQuaternion, Vector3};
use m7_physics::{Car, CarFile, Controls, Ground, Moisture, SoilKind, Terrain};
use m7_scene::format::Cover;
use m7_scene::terrain::BEACH_DRY;
use m7_scene::Surface;
use std::path::Path;
use std::sync::Arc;

const DT: f64 = 0.001;

/// A plane rising at `grade` along +X, of one ground.
struct Slope {
    grade: f64,
    ground: Ground,
}

impl Terrain for Slope {
    fn height(&self, x: f64, _z: f64) -> f64 {
        self.grade * x
    }
    fn ground_near(&self, _x: f64, _z: f64, _y: f64) -> Ground {
        self.ground
    }
}

/// Every car of the repository that drives, and once more with its 4x4 lever in if it has one.
fn cars() -> Vec<(String, CarFile, bool)> {
    let folder = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/cars"));
    let mut names: Vec<String> = std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    let mut all = Vec::new();
    for name in names {
        // (A vehicle that is only parked has no physics; a car whose file is wrong fails here.)
        let text = std::fs::read_to_string(folder.join(&name).join("car.ron")).unwrap();
        if !text.lines().any(|l| l.trim_start().starts_with("physics:")) {
            continue;
        }
        let file = CarFile::of_the_repository(&name);
        if file.params().drive.transfer.is_some() {
            all.push((format!("{name}, lever in"), file.clone(), true));
        }
        all.push((name, file, false));
    }
    assert!(!all.is_empty());
    all
}

const HELD: Controls = Controls { steer: 0.0, throttle: 0.0, brake: 1.0, clutch: 0.0, handbrake: 1.0, shift_up: false, shift_down: false };

/// `car` at rest on its brakes, facing up a slope of `ground`.
fn still(file: &CarFile, lever: bool, grade: f64, ground: Ground) -> Car {
    let mut car = Car::new(file.params());
    car.set_terrain(Arc::new(Slope { grade, ground }));
    car.set_transfer(lever);
    let pose = car.chassis_pose();
    let pitch = UnitQuaternion::from_axis_angle(&Vector3::z_axis(), grade.atan());
    car.set_pose(pose.translation.vector + Vector3::new(0.0, 0.01, 0.0), pitch * pose.rotation);
    for _ in 0..2000 {
        car.step(DT, &HELD);
    }
    car
}

/// Full gas for 5 s with the car held where it stands (a stiff, damped spring at its centre
/// of gravity, as on a rope), then the brakes for a second: how deep the deepest wheel then
/// stands [m].
fn dig(car: &mut Car) -> f64 {
    let at = car.cg_position();
    for i in 0..6000 {
        let (off, v) = (car.cg_position() - at, car.velocity());
        let pull = Vector3::new(-2e5 * off.x - 2e4 * v.x, 0.0, -2e5 * off.z - 2e4 * v.z);
        car.add_external_force(pull, car.cg_position());
        car.step(DT, &if i < 5000 { Controls { throttle: 1.0, ..Default::default() } } else { HELD });
    }
    car.telemetry().wheels.iter().map(|w| w.sinkage).fold(0.0, f64::max)
}

/// Metres gained up the slope in 8 s of half gas, opened over half a second, in first gear.
fn go(car: &mut Car) -> f64 {
    let x = car.cg_position().x;
    for i in 0..8000 {
        car.step(DT, &Controls { throttle: (i as f64 * DT).min(0.5), ..Default::default() });
    }
    assert_eq!(car.fault(), None);
    car.cg_position().x - x
}

/// The one car that hardly moves up 10 % of a dry beach: la Scheggia, 1.3 m in the 8 s, a MISS
/// against every other car's 8 m and more. (On 3 cm of sand she gets 26 m up it.) R brings her back.
const HARDLY_UP_10: &str = "scheggia";

#[test]
fn every_car_gets_going_on_a_dry_beach() {
    let beach = Surface::Ground(Cover::Sand).ground(Moisture::Dry);
    let grades = [0.0, 0.05, 0.10];
    println!("metres in 8 s of half gas on the flat, 5 %, 10 %: from rest / out of the holes dug; and the hole the same spin digs in sand without a bottom, cm");
    let deep = Ground::loose(beach.mu_scale, SoilKind::DrySand.soil());
    let mut faults = Vec::new();
    std::thread::scope(|s| {
        let runs: Vec<_> = cars()
            .into_iter()
            .map(|(name, file, lever)| {
                s.spawn(move || {
                    let mut thin = 0.0f64;
                    let rows = grades.map(|grade| {
                        let first = go(&mut still(&file, lever, grade, beach));
                        let mut car = still(&file, lever, grade, beach);
                        thin = thin.max(dig(&mut car));
                        (first, go(&mut car))
                    });
                    let hole = dig(&mut still(&file, lever, 0.0, deep));
                    (name, rows, thin, hole)
                })
            })
            .collect();
        for r in runs {
            let (name, rows, thin, hole) = r.join().unwrap();
            println!("  {name:20} {}   {:3.0}", rows.map(|(a, b)| format!("{a:5.1} / {b:5.1}")).join("   "), hole * 100.0);
            if thin > BEACH_DRY + 0.001 {
                faults.push(format!("{name}: held, its wheels dig {thin} m into a beach"));
            }
            if hole < 0.10 {
                faults.push(format!("{name}: held, its wheels dig only {hole} m into deep sand"));
            }
            for (grade, (first, again)) in grades.into_iter().zip(rows) {
                if (name.as_str(), grade) == (HARDLY_UP_10, 0.10) {
                    // (Pinned: should she get up it, or slide back, her line here and in the docs is wrong.)
                    if ![first, again].iter().all(|d| (0.5..3.0).contains(d)) {
                        faults.push(format!("{name} at {grade}: {first} m, out of its holes {again} m, 1.3 m before"));
                    }
                } else if first < 5.0 || again < 5.0 {
                    faults.push(format!("{name} at {grade}: {first} m, out of its holes {again} m"));
                }
            }
        }
    });
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn only_a_dry_beach_is_a_thin_layer() {
    let of = |c, m| Surface::Ground(c).ground(m).soil;
    assert_eq!(of(Cover::Sand, Moisture::Dry), Some(SoilKind::DrySand.soil().with_depth(BEACH_DRY)));
    assert_eq!(of(Cover::Sand, Moisture::Wet), Some(SoilKind::WetSand.soil()));
    for m in [Moisture::Dry, Moisture::Wet] {
        for c in Cover::ALL {
            let dry_beach = (c, m) == (Cover::Sand, Moisture::Dry);
            assert!(dry_beach || of(c, m).is_none_or(|s| s.depth == f64::INFINITY), "{c:?} {m:?}");
        }
    }
}
