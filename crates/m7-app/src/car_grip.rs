//! What a car can do on its tyres, for the driver of a gamepad or a finger (`controls::Grip`): its
//! best cornering and the brake pedal at which a second wheel locks, worked out from the car as it is
//! fitted, the ground under its wheels and what they carry. Read from the physics alone.

use crate::controls::Grip;
use m7_physics::driveline::RearValve;
use m7_physics::soil::RUBBER_ON_LOAM;
use m7_physics::tyre::{Slide, TyreParams};
use m7_physics::Car;

/// Of the hardest cornering both axles hold, the share that counts as the car's best (assumed: at
/// the peak itself the slip angle has no end).
const OF_THE_PEAK: f64 = 0.98;
/// The slip ratio past which a wheel is on its way to locking (assumed: well past the tyres'
/// peaks, 0.07 to 0.1).
const LOCKING: f64 = -0.25;
/// The least pedal a second wheel is said to lock at (assumed: with two wheels in the air the car
/// still brakes a little).
const LEAST_LOCK: f64 = 0.03;

/// The time in which the foot follows the grip as it grows [s] (assumed, and held by the scripted
/// stops, `pad_drive_tests`). It eases off at once.
const FOLLOWS_S: f64 = 0.06;
/// In a bend, a wheel that carries less than this share of the car's weight does not count for the second lock (a
/// choice, set beside what the inner rear wheel carries as it locks there, 0 to 7 %: `pad_drive_tests`). It hangs as the
/// car leans and dives, locks at next to no pedal, and would keep the other three from braking.
const HANGS: f64 = 0.07;

/// The grip of one car, kept from tick to tick.
#[derive(Clone, Debug, Default)]
pub struct CarGrip {
    /// What the car's own figures were worked out from (`fitted`).
    fitted: Option<[f64; 13]>,
    now: Grip,
}

impl CarGrip {
    pub fn now(&self) -> Grip {
        self.now
    }

    /// A tick of `dt` seconds later: the second lock follows a growing grip about two thirds of
    /// the way in `FOLLOWS_S`. The car's own figures are worked out when it is fitted otherwise than
    /// the last time. (`handbrake`: it is pulled. `bend`: the driver steers. A car that brakes straight may pull
    /// aside by itself, il Camoscio with 0.45 g: no force on it tells the two apart.)
    pub fn feel(&mut self, car: &Car, handbrake: bool, bend: bool, dt: f64) {
        let fitted = Some(fitted(car));
        if self.fitted != fitted {
            self.fitted = fitted;
            self.now = own_figures(car);
        }
        let (was, is) = (self.now.second_lock, second_lock(car, handbrake, bend));
        self.now.second_lock = is.min(was + (is - was) * (dt / FOLLOWS_S).min(1.0));
    }
}

/// The front and the rear axle: its tyre, its load [N], its track [m].
fn axles(car: &Car) -> [(&TyreParams, f64, f64); 2] {
    let (p, l) = (car.params(), car.info().design_loads);
    [
        (&p.tyre_front, l[0] + l[1], p.track_front),
        (&p.tyre_rear, l[2] + l[3], p.track_rear),
    ]
}

/// What a car's own figures hang on, to know when it was fitted otherwise: its loads, its height, its
/// tracks, and its tyres' side force at a few loads and angles.
fn fitted(car: &Car) -> [f64; 13] {
    let (p, i) = (car.params(), car.info());
    let [a, b, c, d] = i.design_loads;
    let [[f, g, h], [r, s, t]] = axles(car).map(|(t, w, _)| {
        [(0.5 * w, 0.03), (0.5 * w, 0.2), (w, 0.1)].map(|(fz, a)| t.steady(fz, 0.0, a, 0.0).fy)
    });
    let (front, rear) = (p.track_front, p.track_rear);
    [a, b, c, d, i.cg.y, front, rear, f, g, h, r, s, t]
}

/// The cornering [g] of an axle at the slip angle `a` [rad], its outer wheel carrying `dz` [N]
/// more than its half of the load.
fn axle_g(t: &TyreParams, load: f64, dz: f64, a: f64) -> f64 {
    let wheels = [0.5 * load + dz, (0.5 * load - dz).max(1.0)];
    let side = wheels.map(|fz| t.steady(fz, 0.0, a, 0.0).fy.abs());
    side.iter().sum::<f64>() / load
}

/// The figures that are the car's own: its best cornering, that of the axle that gives up first.
fn own_figures(car: &Car) -> Grip {
    let height = car.info().cg.y;
    // The slip angle [rad] at which an axle holds this cornering, if it can. (All of an axle's load
    // goes over by its own roll moment: the anti-roll bars are left out.)
    let need = |(t, load, track): (&TyreParams, f64, f64), g: f64| {
        let dz = load * g * height / track;
        let mut angles = (1..600).map(|n| f64::from(n) * 0.0005);
        angles.find(|a| axle_g(t, load, dz, *a) >= g)
    };
    let axles = axles(car);
    let (mut lo, mut hi) = (0.05, 3.0);
    for _ in 0..12 {
        let g = 0.5 * (lo + hi);
        if axles.iter().all(|x| need(*x, g).is_some()) {
            lo = g;
        } else {
            hi = g;
        }
    }
    let best_g = OF_THE_PEAK * lo;
    let [front, rear] = axles.map(|x| need(x, best_g).unwrap_or(0.0).to_degrees());
    Grip {
        best_g,
        slip_deg: front - rear,
        // (Eased off to what holds in the same tick.)
        second_lock: 1.0,
    }
}

/// The pedal at which a second wheel would lock now: by what each wheel carries, what its
/// cornering takes of its grip, and the ground under it. A wheel that is locking counts as locked.
/// The wheels a pulled handbrake holds are the hand's: the foot goes by the others. In a bend it goes by those that do
/// not hang, as long as there are two: over a crest every wheel hangs, and then all of them count.
fn second_lock(car: &Car, handbrake: bool, bend: bool) -> f64 {
    let (t, p, ground) = (car.telemetry(), car.params(), car.terrain());
    let weight: f64 = car.info().design_loads.iter().sum();
    let foots = |i: &usize| !(handbrake && i / 2 == p.brakes.handbrake_axle);
    let carries = |i: &usize| foots(i) && t.wheels[*i].fz >= HANGS * weight;
    let bend = bend && (0..4).filter(carries).count() > 1;
    let mut pedals: [f64; 4] = std::array::from_fn(|i| {
        if !foots(&i) || (bend && !carries(&i)) {
            return 1.0;
        }
        let w = &t.wheels[i];
        let (tyre, max) = if i < 2 {
            (&p.tyre_front, p.brakes.front_max)
        } else {
            (&p.tyre_rear, p.brakes.rear_max)
        };
        if t.speed.abs() > 3.0 && w.kappa * t.speed.signum() < LOCKING {
            return 0.0;
        }
        let under = ground.ground_near(w.contact.x, w.contact.z, w.contact.y);
        // (On soft ground its shear strength, tread on soil and rubber on soil by their shares, as the physics takes it:
        // `m7_physics::soil`. On loose gravel a wheel that turns holds less than a locked one, and it is to turn.)
        let scale = under.mu_for(tyre.mux);
        let mu = match under.soil {
            Some(s) => {
                let rubber = RUBBER_ON_LOAM * (1.0 - tyre.tread_soil);
                (tyre.tread_soil + rubber) * s.phi.tan()
            }
            None if under.slide == Slide::Ploughs && w.fz > 0.0 => {
                let turning = tyre.steady_on(w.fz, LOCKING, 0.0, 0.0, scale, under.slide, -LOCKING);
                turning.fx.abs() / w.fz
            }
            None => tyre.mu_x(w.fz) * scale,
        };
        let left = ((mu * w.fz).powi(2) - w.fy * w.fy).max(0.0).sqrt();
        let full = left * tyre.radius / max.max(1.0);
        match &p.brakes.rear_valve {
            Some(v) if i > 1 => {
                pedal_before(v, full, 0.5 * (t.wheels[2].travel + t.wheels[3].travel))
            }
            _ => full,
        }
    });
    pedals.sort_by(f64::total_cmp);
    pedals[1].clamp(LEAST_LOCK, 1.0)
}

/// The pedal at which the valve in the rear line lets this part `passed` of its full pressure on, the rear wheels at their mean
/// `travel` [m]: `RearValve::passed` the other way round.
fn pedal_before(v: &RearValve, passed: f64, travel: f64) -> f64 {
    let cut_in = (v.cut_in + v.cut_in_per_travel * travel).max(0.0) / v.line;
    if passed <= cut_in {
        passed
    } else {
        // (A limiter lets nothing more on: no pedal is enough.)
        cut_in + (passed - cut_in) / v.share.max(1e-6)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The valve's own law gives back what was asked for, below its cut-in and above it, for a fixed one and one that
    /// feels the load.
    #[test]
    fn the_pedal_before_a_rear_valve() {
        for (share, per_travel) in [(0.4, 0.0), (0.4, 20e6), (1.0, 0.0)] {
            let v = RearValve {
                line: 10e6,
                cut_in: 2e6,
                share,
                cut_in_per_travel: per_travel,
            };
            for travel in [-0.5, -0.05, 0.0, 0.03] {
                for passed in [0.0, 0.1, 0.2, 0.32, 0.5] {
                    let pedal = pedal_before(&v, passed, travel);
                    let back = v.passed(pedal, travel);
                    assert!(
                        (back - passed).abs() < 1e-12,
                        "{passed} at {travel}: {back}"
                    );
                }
            }
        }
        let limiter = RearValve {
            line: 10e6,
            cut_in: 2e6,
            share: 0.0,
            cut_in_per_travel: 0.0,
        };
        assert!(pedal_before(&limiter, 0.3, 0.0) > 1.0);
    }

    /// The valve is in the limit: with the front brakes out of the way, a slippery road and a valve that cuts in early, the
    /// second lock is the pedal at which the physics' own rear torque uses up the second rear wheel's grip, and a car
    /// without the valve comes to it sooner.
    #[test]
    fn the_second_lock_reckons_with_the_rear_valve() {
        const SLIPPERY: f64 = 0.3;
        for kind in crate::cars::CarKind::all() {
            let lock = |valve: Option<RearValve>| {
                let mut p = kind.params();
                (p.brakes.front_max, p.brakes.rear_max) = (1.0, 3000.0);
                p.brakes.rear_valve = valve;
                let mut car = crate::road_eval::flat_car(&p, 80.0);
                car.set_terrain(std::sync::Arc::new(m7_physics::Flat {
                    height: 0.0,
                    mu_scale: SLIPPERY,
                }));
                let lock = second_lock(&car, false, false);
                let [.., l, r] = &car.telemetry().wheels;
                let tyre = &p.tyre_rear;
                let grip = |w: &m7_physics::WheelTelemetry| {
                    tyre.mu_x(w.fz) * SLIPPERY * w.fz * tyre.radius
                };
                let torque = p.brakes.rear_torque(lock, 0.5 * (l.travel + r.travel));
                let holds = grip(l).max(grip(r));
                assert!(
                    lock < 1.0 && (torque / holds - 1.0).abs() < 0.01,
                    "{}: {torque:.0} Nm at {lock:.2} of the pedal, the wheel holds {holds:.0}",
                    kind.key()
                );
                lock
            };
            let valve = RearValve {
                line: 1.0,
                cut_in: 0.02,
                share: 0.5,
                cut_in_per_travel: 0.5,
            };
            let (with, without) = (lock(Some(valve)), lock(None));
            assert!(
                with > 1.2 * without,
                "{}: {with:.2}, {without:.2}",
                kind.key()
            );
        }
    }
}
