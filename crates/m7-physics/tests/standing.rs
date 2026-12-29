//! A standing car (`standing`): its mass and inertia against the car's own model, and how it stands,
//! slides, rolls, turns and climbs a kerb, against hand calculations. (`-- --nocapture` prints the
//! figures.)

use m7_physics::nalgebra::Vector3;
use m7_physics::standing::{Push, Slider, Standing, G};
use m7_physics::{Car, CarFile, Flat, Terrain};

const DT: f64 = 0.001;
const FLAT: Flat = Flat { height: 0.0, mu_scale: 1.0 };
const CARS: [&str; 5] = ["piera", "paciosa", "camoscio", "peperina", "berta"];

fn standing(key: &str) -> Standing {
    Standing::of(&CarFile::of_the_repository(key))
}

/// A plane that rises by `0` along x and by `1` along z.
struct Slope(f64, f64);
impl Terrain for Slope {
    fn height(&self, x: f64, z: f64) -> f64 {
        self.0 * x + self.1 * z
    }
}

/// A kerb of height `h` across z = 0, its face a ramp of 12 mm as the lot's.
struct Kerb(f64);
impl Terrain for Kerb {
    fn height(&self, _x: f64, z: f64) -> f64 {
        self.0 * (z / 0.012).clamp(0.0, 1.0)
    }
}

fn speed(b: &Slider) -> f64 {
    b.v[0].hypot(b.v[1])
}

/// With its driver's 75 kg put back it is the car's own model, which solves the whole frame.
#[test]
fn it_is_the_cars_own_mass_and_inertia() {
    println!("car        mass   front  cg up  yaw inertia  /(m a b)  slide along, across  handbrake");
    for key in CARS {
        let file = CarFile::of_the_repository(key);
        let s = Standing::of(&file);
        let car = Car::new(file.params());
        let info = car.info();
        let driver: f64 = car.frame_model().def.masses.iter().filter(|m| m.2 == file.physics.chassis.driver.label).map(|m| m.1).sum();
        assert!(driver > 70.0 && driver < 100.0, "{key}: driver {driver}");
        assert!((s.mass + driver - info.total_mass).abs() < 0.01, "{key}: {} + {driver} against {}", s.mass, info.total_mass);
        // The mass centre without the driver, from the model's with.
        let of_driver: Vector3<f64> = (car.frame_model().def.masses.iter())
            .filter(|m| m.2 == file.physics.chassis.driver.label)
            .map(|m| car.frame_model().def.nodes[m.0] * m.1)
            .sum();
        let cg = (info.cg * info.total_mass - of_driver) / s.mass;
        assert!((cg - Vector3::from(s.cg)).norm() < 1e-4, "{key}: {cg:?} against {:?}", s.cg);
        // Its yaw inertia by hand: the car's sprung mass, and its axles as four points at the wheels, about
        // the car's mass centre; then the driver out. (Left out: what a wheel has about its own upright axis.)
        let (a, b) = (s.wheels[0][0] - s.cg[0], s.cg[0] - s.wheels[2][0]);
        let off = |x: f64, z: f64| (x - info.cg.x).powi(2) + (z - info.cg.z).powi(2);
        let (xf, xr) = (s.wheels[0][0], s.wheels[2][0]);
        // (How the axles' mass is shared: by the two mass centres.)
        let front = (info.cg.x * info.total_mass - info.sprung_cg.x * info.sprung_mass - info.unsprung_mass * xr) / (xf - xr);
        let axle = [front, info.unsprung_mass - front];
        let axles: f64 = (0..4).map(|i| 0.5 * axle[i / 2] * off(s.wheels[i][0], s.wheels[i][1])).sum();
        let whole = info.sprung_inertia[(1, 1)] + info.sprung_mass * off(info.sprung_cg.x, info.sprung_cg.z) + axles;
        let seat: f64 = (car.frame_model().def.masses.iter())
            .filter(|m| m.2 == file.physics.chassis.driver.label)
            .map(|m| m.1 * off(car.frame_model().def.nodes[m.0].x, car.frame_model().def.nodes[m.0].z))
            .sum();
        let by_hand = whole - seat - s.mass * off(s.cg[0], s.cg[2]);
        println!("{key}: yaw inertia {:.1}, by hand {by_hand:.1}, its axles {axles:.1}", s.yaw_inertia);
        assert!((s.yaw_inertia / by_hand - 1.0).abs() < 0.03, "{key}: {} against {by_hand}", s.yaw_inertia);
        println!(
            "{key:9} {:6.1}  {:.3}  {:.3}  {:7.1}      {:.3}     {:.3}, {:.3}        {:?}  {:?}",
            s.mass, b / (a + b), s.cg[1], s.yaw_inertia, s.yaw_inertia / (s.mass * a * b), s.tyres[0].slide.0, s.tyres[0].slide.1, s.handbrake, s.tyres[0]
        );
    }
}

/// On a slope of 10 degrees, whatever way it points, a car nobody touches stays where it is.
#[test]
fn it_stands_on_a_slope_of_ten_degrees() {
    let t = 10f64.to_radians().tan();
    let mut worst = 0f64;
    for key in CARS {
        let s = standing(key);
        for turn in 0..8 {
            let g = Slope(t, 0.0);
            let yaw = turn as f64 * std::f64::consts::FRAC_PI_4;
            let mut b = Slider::new(&s, [0.0; 2], yaw, f64::INFINITY, &g);
            let from = b;
            for _ in 0..2000 {
                b.step(&s, &g, &[], DT);
            }
            let settled = b;
            for _ in 0..20000 {
                b.step(&s, &g, &[], DT);
            }
            let (sag, creep) = ((settled.at[0] - from.at[0]).hypot(settled.at[1] - from.at[1]), (b.at[0] - settled.at[0]).hypot(b.at[1] - settled.at[1]));
            worst = worst.max(sag);
            assert!(sag < 0.004 && creep < 1e-4 && speed(&b) < 1e-5, "{key} at {turn}/8: sags {sag:.4} m, creeps {creep:.6} m in 20 s");
        }
    }
    println!("10 degrees: moves {:.2} mm at most", worst * 1e3);
}

/// Set sliding sideways, all four tyres scrub: it stops after v² / (2 mu g).
#[test]
fn it_slides_to_a_stop_as_its_tyres_say() {
    for key in CARS {
        let s = standing(key);
        let mut b = Slider::new(&s, [0.0; 2], 0.0, 0.0, &FLAT);
        b.v = [0.0, 5.0];
        let from = b.at[1];
        let mut last = b.energy(&s).0;
        for _ in 0..5000 {
            b.step(&s, &FLAT, &[], DT);
            let now = b.energy(&s).0;
            // (What the carcasses give back when it has stopped.)
            assert!(now <= last + 5.0, "{key}: gains {} J", now - last);
            last = now;
        }
        let mu = 0.5 * (s.tyres[0].slide.1 + s.tyres[1].slide.1);
        let (went, want) = (b.at[1] - from, 25.0 / (2.0 * mu * G));
        println!("{key}: from 5 m/s sideways {went:.2} m, by hand {want:.2} m; turned {:.1} deg", b.yaw.to_degrees());
        assert!((went / want - 1.0).abs() < 0.12 && speed(&b) < 1e-3, "{key}: {went} m against {want}");
    }
}

/// Pushed along, only the braked axle drags.
#[test]
fn along_the_car_only_the_handbrake_holds_it() {
    for key in CARS {
        let s = standing(key);
        let mut b = Slider::new(&s, [0.0; 2], 0.0, 0.0, &FLAT);
        b.v = [5.0, 0.0];
        let from = b.at[0];
        for _ in 0..8000 {
            b.step(&s, &FLAT, &[], DT);
        }
        let went = b.at[0] - from;
        // By hand: the rear axle's load falls by the braking's moment, its tyres slide or its drums do.
        let (a, c) = (s.wheels[0][0] - s.cg[0], s.cg[0] - s.wheels[2][0]);
        let (l, mu) = (a + c, s.tyres[1].slide.0);
        let sliding = mu * s.mass * G * a / (l + mu * s.cg[1]);
        let force = sliding.min(2.0 * s.handbrake[1] / s.tyres[1].radius) + s.tyres[0].rolling * s.mass * G * c / l;
        let want = 12.5 * s.mass / force;
        println!("{key}: from 5 m/s forward {went:.2} m, by hand {want:.2} m");
        assert!((went / want - 1.0).abs() < 0.08 && speed(&b) < 1e-3, "{key}: {went} m against {want}");
    }
}

/// A short push of `j` [N s] at its tail's corner gives it j / m, and turns it by the lever.
#[test]
fn a_push_gives_it_its_momentum() {
    let s = standing("piera");
    let mut b = Slider::new(&s, [0.0; 2], 0.0, 0.0, &FLAT);
    let (arm, j, n) = (-1.4 - s.cg[0], 1500.0, 5);
    for _ in 0..n {
        let at = Vector3::new(b.at[0] + arm, s.cg[1], b.at[1]);
        b.step(&s, &FLAT, &[Push { at, force: Vector3::new(0.0, 0.0, j / (n as f64 * DT)) }], DT);
    }
    // (Its tyres take up to mu m g over the 5 ms.)
    let tyres = 1.1 * s.mass * G * n as f64 * DT / s.mass;
    assert!((b.v[1] - j / s.mass).abs() < tyres, "{} m/s against {}", b.v[1], j / s.mass);
    let w = -arm * j / s.yaw_inertia;
    assert!((b.w - w).abs() < 0.05 * w.abs(), "{} rad/s against {w}", b.w);
}

/// Going up a kerb takes the work of lifting the wheels' loads.
#[test]
fn a_kerb_takes_the_lift_of_its_wheels() {
    let s = standing("piera");
    let (h, g) = (0.12, Kerb(0.12));
    let up = |v: f64| {
        // Nose to the right (+z), its front wheels 0.5 m from the kerb, no handbrake: it rolls.
        let free = Standing { handbrake: [0.0; 2], ..s };
        let mut b = Slider::new(&free, [0.0, -s.wheels[0][0] - 0.5], -std::f64::consts::FRAC_PI_2, f64::INFINITY, &g);
        b.v = [0.0, v];
        for _ in 0..3000 {
            b.step(&free, &g, &[], DT);
            assert!(b.is_finite());
        }
        b.ground
    };
    // By hand: the front pair's share of m g h is m v² / 2.
    let share = (s.cg[0] - s.wheels[2][0]) / (s.wheels[0][0] - s.wheels[2][0]);
    let v = (2.0 * G * h * share).sqrt();
    let (slow, fast) = (up(0.9 * v), up(1.25 * v));
    println!("the front wheels need {v:.2} m/s: at 0.9 of it {slow:?}, at 1.25 {fast:?}");
    assert!(slow.iter().all(|y| *y < 0.02), "{slow:?}");
    assert!(fast[0] > 0.11 && fast[1] > 0.11, "{fast:?}");
}

/// Pushed hard at the height of its roof its tyres carry its weight and no more: it is as fast as the
/// push less their grip makes it, and it comes to rest.
#[test]
fn pushed_hard_at_the_roof_it_slides_and_stops() {
    let s = standing("berta");
    let mut b = Slider::new(&s, [0.0; 2], 0.0, 0.0, &FLAT);
    let mut top = 0.0;
    for i in 0..6000 {
        let at = Vector3::new(b.at[0], 1.8, b.at[1]);
        let force = Vector3::new(0.0, 0.0, if i < 300 { 60e3 } else { 0.0 });
        b.step(&s, &FLAT, &[Push { at, force }], DT);
        assert!(b.is_finite());
        if i == 299 {
            top = speed(&b);
        }
    }
    let grip = 0.5 * (s.tyres[0].slide.1 + s.tyres[1].slide.1) * G;
    let (want, went) = ((60e3 / s.mass - grip) * 0.3, b.at[1]);
    let far = 0.5 * want * 0.3 + want * want / (2.0 * grip);
    println!("60 kN for 0.3 s at 1.8 m: {top:.2} m/s, by hand {want:.2}; stops after {went:.2} m, by hand {far:.2}");
    assert!((top / want - 1.0).abs() < 0.03, "{top} m/s against {want}");
    assert!((went / far - 1.0).abs() < 0.05 && speed(&b) < 1e-3, "{went} m against {far}, at {} m/s", speed(&b));
}
