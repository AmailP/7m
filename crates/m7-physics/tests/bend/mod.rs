//! A bend at 80 km/h on dry tarmac, the steering wheel then held still: how far the tail comes round while the car slows.

use m7_physics::nalgebra::Vector3;
use m7_physics::params::CarParams;
use m7_physics::{Car, Controls};

const DT: f64 = 0.001;

/// Largest angle of the tail [deg] from the moment the throttle shuts and the pedal goes to `brake`, down to 20 km/h, after four seconds'
/// building up of a bend of `want` g in fourth and three seconds in it. She must have got into that bend.
pub fn tail_on_the_brake(p: &CarParams, want: f64, brake: f64) -> f64 {
    let v = 80.0 / 3.6;
    let mut car = Car::new(p.clone());
    for _ in 1..4 {
        car.step(DT, &Controls { shift_up: true, ..Default::default() });
        for _ in 0..700 {
            car.step(DT, &Controls::default());
        }
    }
    assert_eq!(car.gear(), 4);
    car.set_motion(Vector3::new(v, 0.0, 0.0), Vector3::zeros());
    let (mut steer, mut sum, mut worst) = (0.0f64, 0.0f64, 0.0f64);
    for i in 0..60_000 {
        let t = *car.telemetry();
        let mut c = Controls { brake, ..Default::default() };
        if i < 7000 {
            let g = (t.yaw_rate * t.speed / 9.81).abs();
            steer = (steer + 0.0004 * (want * (i as f64 / 4000.0).min(1.0) - g)).clamp(0.0, 1.0);
            let e = v - t.speed;
            sum = (sum + e * DT).clamp(-2.0, 2.0);
            c.throttle = (0.2 + 0.5 * e + 0.3 * sum).clamp(0.0, 1.0);
            c.brake = 0.0;
            assert!(i < 6999 || (g - want).abs() < 0.03, "{g} g and not {want}");
        } else if t.speed < 20.0 / 3.6 {
            break;
        } else {
            let u = car.chassis_pose().rotation.inverse() * car.velocity();
            worst = worst.max(u.z.atan2(u.x).to_degrees().abs());
        }
        c.steer = steer;
        car.step(DT, &c);
    }
    assert_eq!(car.fault(), None);
    println!("{want} g, pedal {brake}: the tail {worst:.1} deg");
    worst
}
