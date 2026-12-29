//! A car that stands with nobody in it, and how it slides when something pushes it.
//!
//! [`Standing`] is what such a car is as one body: its mass, where its mass centre is, its inertia in
//! yaw, its tyres' grip and what its handbrake holds. A car with a file of its own physics gives them
//! from that (`Standing::of`); of one without, its file says them.
//!
//! [`Slider`] is its motion: three degrees of freedom on the ground (along, across, yaw). Its height and
//! its tilt follow the ground under its wheels. **It does not roll over**, and its body does not move
//! on its springs: both are left out.
//!
//! The wheels. Each contact patch is held to the ground by its tyre's carcass, a spring with some
//! damping, up to what the tyre can give: so a car stands still on a slope, and a push moves it by
//! millimetres before it slides. Along the car a wheel gives no more than its handbrake and its rolling
//! resistance hold: beyond that it turns. A wheel that turns also gives way sideways as it rolls (the
//! relaxation length). The most a patch gives in any direction is the locked tyre's sliding force: the
//! few percent more that a tyre gives just before it slides are left out.
//!
//! The ground. Its slope under a patch pushes the wheel's load downhill. A patch has a length and a
//! width, and its height is the ground's mean over them: so going up a kerb takes the work of lifting
//! the wheel's load by the kerb's height, over the patch's length or its width.

use crate::car_file::CarFile;
use crate::chassis::FlexTable;
use crate::fem::Section;
use crate::frame::{FrameModel, TubeKind};
use crate::axle::Attach;
use crate::terrain::Terrain;
use crate::tyre::TyreParams;
use nalgebra::{Matrix3, Vector3};
use serde::Deserialize;

/// Gravity [m/s²].
pub const G: f64 = 9.81;

/// Damping of a tyre's carcass at standstill, as a share of the critical damping of the whole car on
/// its four tyres (estimate: car bodies shaken on their tyres ring for one or two swings).
const CARCASS_DAMPING: f64 = 0.2;

/// A tyre of a standing car.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StandingTyre {
    /// Unloaded radius [m].
    pub radius: f64,
    /// The contact patch's length and width [m].
    pub patch: (f64, f64),
    /// The locked tyre's sliding force along and across it, as a share of the load, on the reference
    /// dry asphalt.
    pub slide: (f64, f64),
    /// The carcass' stiffness along and across [N/m].
    pub stiffness: (f64, f64),
    /// How far a wheel rolls while its force across follows a new slip angle [m].
    pub relaxation: f64,
    /// Rolling resistance, as a share of the load.
    pub rolling: f64,
}

/// A standing car as one body. Lengths from the middle of its wheelbase, forward and to the right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standing {
    /// Mass with nobody aboard [kg].
    pub mass: f64,
    /// The mass centre: forward, up from the ground, right [m].
    pub cg: [f64; 3],
    /// Inertia in yaw about the mass centre [kg m²].
    pub yaw_inertia: f64,
    /// The wheels' contacts, forward and right [m]: FL, FR, RL, RR.
    pub wheels: [[f64; 2]; 4],
    /// Front and rear.
    pub tyres: [StandingTyre; 2],
    /// What the handbrake holds at each wheel, front and rear [Nm].
    pub handbrake: [f64; 2],
}

impl StandingTyre {
    fn of(t: &TyreParams, fz: f64) -> StandingTyre {
        let along = t.steady(fz, -1.0, 0.0, 0.0).fx.abs() / fz;
        // (A slip angle of 90° has no slope to divide by: a hair less.)
        let across = t.steady(fz, 0.0, 89.9f64.to_radians(), 0.0).fy.abs() / fz;
        let sink = fz / t.k_radial;
        StandingTyre {
            radius: t.radius,
            // The chord of the unloaded circle at the tyre's deflection.
            patch: (2.0 * (sink * (2.0 * t.radius - sink)).sqrt(), t.width),
            slide: (along, across),
            stiffness: (t.carcass_kx, t.carcass_ky),
            relaxation: t.cornering_stiffness(fz) / t.carcass_ky,
            rolling: t.rolling_resistance,
        }
    }
}

impl Standing {
    /// A car of a file with physics, on the tyres it comes with, without its driver.
    pub fn of(file: &CarFile) -> Standing {
        let p = file.params();
        let mut def = p.body.frame.clone();
        // (The frame's masses hold the driver under the driver's own label.)
        let driver = &file.physics.chassis.driver.label;
        def.masses.retain(|m| m.2 != *driver);

        // The sprung mass: the tubes as rods, the panels' at their corners, the rest at the nodes.
        let mut mass = 0.0;
        let mut first = Vector3::zeros();
        let mut about = Matrix3::zeros();
        let round = |r: &Vector3<f64>| Matrix3::identity() * r.norm_squared() - r * r.transpose();
        let mut add = |kg: f64, at: Vector3<f64>, own: Matrix3<f64>| {
            mass += kg;
            first += at * kg;
            about += round(&at) * kg + own;
        };
        let f = &p.frame_params;
        for &(a, b, kind) in &def.tubes {
            let area = match kind {
                TubeKind::Main => Section::square(f.main_size, f.main_wall).area,
                _ => Section::round(f.secondary_size, f.secondary_wall).area,
            };
            let along = def.nodes[b] - def.nodes[a];
            let kg = f.steel.rho * area * along.norm();
            add(kg, (def.nodes[a] + def.nodes[b]) * 0.5, round(&along) * (kg / 12.0));
        }
        for c in &def.panels {
            let x = c.map(|i| def.nodes[i]);
            let area = 0.5 * (x[2] - x[0]).cross(&(x[3] - x[1])).norm();
            for at in x {
                add(f.panel_material.rho * area * f.panel_thickness / 4.0, at, Matrix3::zeros());
            }
        }
        for (n, kg, _) in &def.masses {
            add(*kg, def.nodes[*n], Matrix3::zeros());
        }
        // The axles and wheels, as the car's own model builds them.
        let frame = FrameModel::bare(def);
        let mut flex = FlexTable::new(&frame);
        let mut at = Attach { frame: &frame, flex: &mut flex };
        let mut wheels = [[0.0; 2]; 4];
        for axle in 0..2 {
            for b in p.axle(axle).build_assemblies(axle == 0, &mut at) {
                add(b.def.mass, b.def.cg0, b.def.inertia);
                for c in 0..b.def.n_coords {
                    let hub = b.def.cg0 + b.def.wheel[c];
                    wheels[2 * axle + b.sides[c] as usize] = [hub.x, hub.z];
                }
            }
        }
        let cg = first / mass;
        let inertia = about - round(&cg) * mass;
        let mut handbrake = [0.0; 2];
        handbrake[p.brakes.handbrake_axle] = p.brakes.handbrake_max;
        let mut s = Standing {
            mass,
            cg: [cg.x, cg.y, cg.z],
            yaw_inertia: inertia[(1, 1)],
            wheels,
            tyres: [0, 1].map(|a| StandingTyre::of(p.tyre(a), 0.25 * mass * G)),
            handbrake,
        };
        // (At the loads the car puts on them.)
        let loads = s.loads(0.0, [0.0; 2]);
        s.tyres = [0, 1].map(|a| StandingTyre::of(p.tyre(a), 0.5 * (loads[2 * a] + loads[2 * a + 1])));
        s
    }

    /// The most wheel `i` gives along the car before it turns, under the load `fz` [N].
    fn hold(&self, i: usize, fz: f64) -> f64 {
        let t = &self.tyres[i / 2];
        self.handbrake[i / 2] / t.radius + t.rolling * fz
    }

    fn weight(&self) -> f64 {
        self.mass * G
    }

    /// The wheels' loads [N] with `down` more on the car [N] and the moments `tip` that push its nose
    /// down and its right side down [Nm]. What tips the car sideways is shared by the two axles alike
    /// (their springs' shares are left out). A wheel does not pull: where one would lift, the other of
    /// its pair has it all, and the car stays down (it does not roll over).
    fn loads(&self, down: f64, tip: [f64; 2]) -> [f64; 4] {
        let w = &self.wheels;
        let (xf, xr) = (0.5 * (w[0][0] + w[1][0]), 0.5 * (w[2][0] + w[3][0]));
        let total = (self.weight() + down).max(0.0);
        let front = ((total * (self.cg[0] - xr) + tip[0]) / (xf - xr)).clamp(0.0, total);
        let axle = |load: f64, l: usize| {
            let (zl, zr) = (w[l][1], w[l + 1][1]);
            let right = ((load * (self.cg[2] - zl) + 0.5 * tip[1]) / (zr - zl)).clamp(0.0, load);
            [load - right, right]
        };
        let ([a, b], [c, d]) = (axle(front, 0), axle(total - front, 2));
        [a, b, c, d]
    }
}

/// A push on the car: where [m] and how much [N], world axes.
#[derive(Clone, Copy, Debug)]
pub struct Push {
    pub at: Vector3<f64>,
    pub force: Vector3<f64>,
}

/// A standing car as it moves. World axes: x forward (east), y up, z right (south); yaw about y, a nose
/// at 0 points along x.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slider {
    /// The mass centre over the ground (x, z) [m] and its speed [m/s].
    pub at: [f64; 2],
    pub v: [f64; 2],
    pub yaw: f64,
    /// Yaw rate [rad/s].
    pub w: f64,
    /// The ground's height under each wheel [m].
    pub ground: [f64; 4],
    /// Each patch's carcass, stretched along and across the car [m].
    stretch: [[f64; 2]; 4],
    /// The moments of the step before, nose down and right side down [Nm], and the push down [N]: the
    /// loads follow the forces by one step.
    tip: [f64; 2],
    down: f64,
}

impl Slider {
    /// The car `s` standing with the middle of its wheelbase at `mid` (x, z) and its nose at `yaw`, on
    /// the ground nearest under `y`.
    pub fn new(s: &Standing, mid: [f64; 2], yaw: f64, y: f64, ground: &dyn Terrain) -> Slider {
        let mut b = Slider {
            at: [0.0; 2],
            v: [0.0; 2],
            yaw,
            w: 0.0,
            ground: [y; 4],
            stretch: [[0.0; 2]; 4],
            tip: [0.0; 2],
            down: 0.0,
        };
        let c = b.out([s.cg[0], s.cg[2]]);
        b.at = [mid[0] + c[0], mid[1] + c[1]];
        b.ground = std::array::from_fn(|i| {
            let p = b.wheel(s, i);
            ground.height_near(p[0], p[1], y)
        });
        b.settle(s);
        b
    }

    /// Stretch the tyres by what holds the car on its slope as it stands: along by its handbrake, across
    /// by each wheel for its own load.
    fn settle(&mut self, s: &Standing) {
        let (_, rise) = self.plane(s);
        self.tip = rise.map(|r| -s.weight() * r * s.cg[1]);
        let lean = 1.0 + rise[0].powi(2) + rise[1].powi(2);
        let loads = s.loads(0.0, self.tip).map(|f| f / lean);
        let hold: [f64; 4] = std::array::from_fn(|i| s.hold(i, loads[i]));
        let (all, down) = (hold.iter().sum::<f64>(), loads.iter().sum::<f64>() * rise[0]);
        for i in 0..4 {
            let k = s.tyres[i / 2].stiffness;
            self.stretch[i] = [-down * hold[i] / all / k.0, -loads[i] * rise[1] / k.1];
        }
    }

    /// A direction of the car (forward, right) over the ground (x, z).
    pub fn out(&self, d: [f64; 2]) -> [f64; 2] {
        let (s, c) = self.yaw.sin_cos();
        [d[0] * c + d[1] * s, -d[0] * s + d[1] * c]
    }

    /// A direction over the ground, as the car has it.
    fn own(&self, d: [f64; 2]) -> [f64; 2] {
        let (s, c) = self.yaw.sin_cos();
        [d[0] * c - d[1] * s, d[0] * s + d[1] * c]
    }

    /// The middle of its wheelbase (x, z).
    pub fn mid(&self, s: &Standing) -> [f64; 2] {
        let c = self.out([s.cg[0], s.cg[2]]);
        [self.at[0] - c[0], self.at[1] - c[1]]
    }

    /// Where wheel `i` stands (x, z).
    pub fn wheel(&self, s: &Standing, i: usize) -> [f64; 2] {
        let d = self.out([s.wheels[i][0] - s.cg[0], s.wheels[i][1] - s.cg[2]]);
        [self.at[0] + d[0], self.at[1] + d[1]]
    }

    /// The speed of what is fixed to the car at (x, z).
    pub fn speed_at(&self, p: [f64; 2]) -> [f64; 2] {
        let r = [p[0] - self.at[0], p[1] - self.at[1]];
        [self.v[0] + self.w * r[1], self.v[1] - self.w * r[0]]
    }

    /// The plane through its wheels' ground: its height under the mass centre, and how much it rises
    /// forward and to the right.
    pub fn plane(&self, s: &Standing) -> (f64, [f64; 2]) {
        let (g, w) = (&self.ground, &s.wheels);
        let (front, rear) = (0.5 * (g[0] + g[1]), 0.5 * (g[2] + g[3]));
        let long = (front - rear) / (0.5 * (w[0][0] + w[1][0] - w[2][0] - w[3][0]));
        let wide = 0.5 * ((g[1] - g[0]) / (w[1][1] - w[0][1]) + (g[3] - g[2]) / (w[3][1] - w[2][1]));
        let mean = [0, 1].map(|k| 0.25 * w.iter().map(|p| p[k]).sum::<f64>());
        let h = 0.25 * g.iter().sum::<f64>() + long * (s.cg[0] - mean[0]) + wide * (s.cg[2] - mean[1]);
        (h, [long, wide])
    }

    /// Kinetic energy, and energy in gravity from height 0 [J].
    pub fn energy(&self, s: &Standing) -> (f64, f64) {
        let v2 = self.v[0].powi(2) + self.v[1].powi(2);
        let loads = s.loads(0.0, [0.0; 2]);
        let up = loads.iter().zip(&self.ground).map(|(f, h)| f * h).sum();
        (0.5 * s.mass * v2 + 0.5 * s.yaw_inertia * self.w.powi(2), up)
    }

    pub fn is_finite(&self) -> bool {
        self.at.iter().chain(&self.v).chain(&self.ground).chain([&self.yaw, &self.w]).all(|v| v.is_finite())
    }

    /// Stop it where it is. (Its tyres stay stretched: on a slope they hold it.)
    pub fn stop(&mut self) {
        self.v = [0.0; 2];
        self.w = 0.0;
    }

    /// Forward by `dt` [s] on `ground` under `pushes`.
    pub fn step(&mut self, s: &Standing, ground: &dyn Terrain, pushes: &[Push], dt: f64) {
        let (h, rise) = self.plane(s);
        let lean = 1.0 + rise[0].powi(2) + rise[1].powi(2);
        let loads = s.loads(self.down, self.tip).map(|f| f / lean);
        let mut force = [0.0; 2];
        let mut turn = 0.0;
        let mut add = |p: [f64; 2], f: [f64; 2]| {
            force[0] += f[0];
            force[1] += f[1];
            turn += p[1] * f[0] - p[0] * f[1];
        };
        let own_v = self.own(self.v);
        let mut on_wheels = [0.0; 2];
        for i in 0..4 {
            let t = &s.tyres[i / 2];
            let r = [s.wheels[i][0] - s.cg[0], s.wheels[i][1] - s.cg[2]];
            // (own axes: turning left, w > 0, moves what is to the right forward)
            let v = [own_v[0] + self.w * r[1], own_v[1] - self.w * r[0]];
            let p = self.wheel(s, i);
            let (y, fz) = (self.ground[i], loads[i]);
            // The ground's rise over the patch, along and across.
            let half = [0.5 * t.patch.0, 0.5 * t.patch.1];
            let side = |d: [f64; 2]| {
                let d = self.out(d);
                ground.height_near(p[0] + d[0], p[1] + d[1], y)
            };
            let ends = [side([half[0], 0.0]), side([-half[0], 0.0]), side([0.0, half[1]]), side([0.0, -half[1]])];
            let up = [(ends[0] - ends[1]) / t.patch.0, (ends[2] - ends[3]) / t.patch.1];
            // What the patch holds.
            let grip = fz * ground.mu_near(p[0], p[1], y);
            let most = [t.slide.0 * grip, t.slide.1 * grip];
            let hold = s.hold(i, fz);
            let damp = CARCASS_DAMPING * (s.mass * 0.25).sqrt();
            let k = [t.stiffness.0, t.stiffness.1];
            let e = &mut self.stretch[i];
            let f0 = -k[0] * e[0] - 2.0 * damp * k[0].sqrt() * v[0];
            let rolls = f0.abs() > hold && hold < most[0];
            e[0] += v[0] * dt;
            e[1] += v[1] * dt;
            if rolls {
                e[1] -= e[1] * (v[0].abs() / t.relaxation * dt).min(1.0);
            }
            let mut f = [0, 1].map(|a| -k[a] * e[a] - 2.0 * damp * k[a].sqrt() * v[a]);
            f[0] = f[0].clamp(-hold, hold);
            let used = if most[0] > 0.0 && most[1] > 0.0 { (f[0] / most[0]).hypot(f[1] / most[1]) } else { f64::INFINITY };
            if used > 1.0 {
                f = f.map(|f| f / used);
            }
            // (A carcass is stretched no further than its force.)
            for a in 0..2 {
                let last = f[a].abs() / k[a];
                e[a] = e[a].clamp(-last, last);
            }
            let f = [f[0] - fz * up[0], f[1] - fz * up[1]];
            on_wheels = [on_wheels[0] + f[0], on_wheels[1] + f[1]];
            add(r, f);
        }
        // What tips it: the ground's force at the wheels, its mass centre leaning downhill over them, the
        // pushes where they are.
        let high = s.cg[1];
        let mut tip = [0, 1].map(|a| -(on_wheels[a] + s.weight() * rise[a]) * high);
        let mut down = 0.0;
        for p in pushes {
            let f = self.own([p.force.x, p.force.z]);
            let r = self.own([p.at.x - self.at[0], p.at.z - self.at[1]]);
            let up = p.at.y - (h + high);
            add(r, f);
            tip[0] += f[0] * up - r[0] * p.force.y;
            tip[1] += f[1] * up - r[1] * p.force.y;
            down -= p.force.y;
        }
        (self.tip, self.down) = (tip, down);
        let a = self.out([force[0] / s.mass, force[1] / s.mass]);
        self.v = [self.v[0] + a[0] * dt, self.v[1] + a[1] * dt];
        self.w += turn / s.yaw_inertia * dt;
        self.at = [self.at[0] + self.v[0] * dt, self.at[1] + self.v[1] * dt];
        self.yaw += self.w * dt;
        for i in 0..4 {
            let p = self.wheel(s, i);
            self.ground[i] = ground.height_near(p[0], p[1], self.ground[i]);
        }
    }
}
