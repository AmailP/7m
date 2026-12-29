//! What feeds a car's lamps: a generator the engine turns, a battery and the wires between, and
//! from it the lamps' light and colour. The slower the engine, the less the generator gives and the
//! more the battery has to: the lamps are dimmer and yellower.
//!
//! The generator is joined to the battery at every speed: where it makes less than the battery
//! holds, current flows back into it. They are parted only while the engine stands still. That is
//! our choice: a real car of this kind has a cut-out, a relay that joins them at one voltage and
//! parts them later, once enough current flows back.
//!
//! The engine's beat is in it, in two ways. Each firing speeds the crank up and each compression
//! slows it down (`Crank`), and the generator's voltage goes with its speed: a sound battery takes
//! that in, a bad one lets it through to the lamps. And before each firing the ignition coil
//! draws its current through the battery and a wire it shares with the lamps (`Supply::shared`).
//! The filaments let a part of both through (`FILAMENT_S`), and a car's file may have more of it
//! shown than these figures give, by eye (`Crank::look`). An engine out of gear also wanders,
//! since no two firings are equally strong (`Supply::uneven`).
//!
//! The figures are the car's own (`m7_supply` of its headlamps' place, `lamp_file.rs`); a car
//! that says none has lamps that are always the same. The engine is read from the simulation and
//! nothing goes back to it.

use bevy::prelude::LinearRgba;

/// A car's generator, battery and wires.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Supply {
    /// The generator, giving nothing, makes `reaches` [V] at the engine's speed `starts` [rpm],
    /// and its field dies away below the speed `dies` [rpm].
    pub starts: f32,
    pub reaches: f32,
    pub dies: f32,
    /// The generator's own resistance, brushes and cable with it [ohm], and how long its field
    /// takes to follow its voltage [s].
    pub inner: f32,
    pub field: f32,
    /// The most it gives [A], and the voltage its regulator holds [V].
    pub amps: f32,
    pub volts: f32,
    /// What the lamps take at `BEAM_V`, the headlamps on [A] (taken with the headlamps off too).
    pub load: f32,
    /// The battery at rest [V] and its resistance [ohm]; how far its voltage goes down as it
    /// gives and up as it is charged, beyond the resistance [V].
    pub rest: f32,
    pub ohms: f32,
    pub sag: f32,
    pub lift: f32,
    /// The wires and contacts the lamps share with the ignition coil [ohm], and what is lost in
    /// those of the lamps alone [V].
    pub shared: f32,
    pub wire: f32,
    /// The ignition coil's resistance [ohm] and inductance [H], and the share of the time between
    /// two firings in which the points are closed.
    pub coil: f32,
    pub henry: f32,
    pub dwell: f32,
    /// How much the work of one firing differs from the next, as a share of it (one standard
    /// deviation).
    pub uneven: f32,
    /// The filaments' temperature at `BEAM_V` [K].
    pub kelvin: f32,
    /// What makes the engine's speed swing within a turn; without it the engine turns evenly.
    pub crank: Option<Crank>,
}

/// What the swing of the crank's speed comes from, beside the engine's own figures (`Turning`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crank {
    /// What one cylinder sweeps [m3], and how many times it squeezes it.
    pub swept: f32,
    pub squeeze: f32,
    /// [m]
    pub stroke: f32,
    pub rod: f32,
    /// What goes up and down in one cylinder [kg].
    pub piston: f32,
    /// What the engine turns by its belt, as felt at the crank [kg m2].
    pub belt: f32,
    /// How many times the calculated size of each firing's beat the lamps show, this swing's and
    /// the ignition coil's. 1 is the calculated size; more is set by eye and derived from nothing.
    pub look: f32,
}

/// The voltage at which the beams of `assets/beams/` were measured (the files of the measured ones
/// say so; assumed for those derived from them) [V].
const BEAM_V: f32 = 12.8;
/// The light goes with this power of the voltage at `BEAM_V`, the trade's usual figure, and with a
/// higher one below it: `ln light = 3.4 u - 0.7 u^2`, u = ln(volts / `BEAM_V`), fitted at 6, 8 and
/// 10 V to a hot body's light as the eye sees it, its temperature going with the fourth root of the
/// lamp's power (`AMPS_POWER`).
const LIGHT_POWER: f32 = 3.4;
const LIGHT_BEND: f32 = 0.7;
/// A lamp's current goes with this power of its voltage, the filament's temperature with the
/// other: the trade's usual figures (the second for the colour alone).
const AMPS_POWER: f32 = 0.55;
const KELVIN_POWER: f32 = 0.42;
/// How long the filament of a 12 V, 40 W lamp takes to follow the voltage at `BEAM_V` [s]: 0.053
/// from its power, its temperature and tungsten's heat (a bare wire of 25 mg at 2800 K); up to
/// 0.095 from a mains lamp's measured 0.019, by power and voltage. Between them, an estimate.
const FILAMENT_S: f32 = 0.07;
/// The same for each `Bulb`, as shares of it: by the power to 2/3 for 21 W; for 5 W that gives a
/// quarter, and its cooler filament is slower (estimate).
const BULBS: [f32; 3] = [1.0, 0.65, 0.33];
/// A cooler filament is slower, by this power of the voltage (derived: its temperature, its power,
/// tungsten's heat).
const SLOWER_POWER: f32 = -1.0;
/// The steps in which the coil and the filaments are followed [s]: the first as calculated, the
/// second where the beat is shown larger (longer ones move the firings enough to pulse slowly
/// then). And the longest time followed in one go (a frame that took longer).
const STEP_S: [f32; 2] = [5e-4, 1e-4];
const LONGEST_S: f32 = 0.25;
/// `Crank::look` goes back to the calculated size between these numbers of firings a frame: with
/// more than half a firing a frame the frames cannot show the beat, and what is left of it comes
/// back as a slow pulse.
const LOOK_ENDS: [f32; 2] = [0.55, 0.7];
/// Under this speed an engine does not run by itself: the wander's figures are taken at it [rpm].
const SLOWEST_RPM: f32 = 300.0;
/// How soon the wander is gone once the car's mass holds the engine [s]. An estimate.
const HELD_S: f32 = 0.1;
/// How long the battery's `sag` and `lift` take [s], and the current at which they are half
/// there [A]. Both estimates.
const BATTERY_S: f32 = 2.0;
const HALF_A: f32 = 2.0;

/// What is left of the generator's field when it stands [V]. An estimate; it only lets the field
/// come up again.
const LEFT_V: f32 = 0.5;
/// The air's pressure [Pa], and the powers' excess over 1 by which the gas loses pressure.
const AIR: f32 = 1.013e5;
const GAS: f32 = 0.3;
/// The pressure in the inlet, by the mean pressure the engine works with, both as shares of the
/// air's: 0.35 at idle to 0.95 at full throttle (estimate, from the twin's).
const INLET: [f32; 2] = [0.26, 0.098];
/// In gear the car's half shafts are soft and leave the flywheel nearly alone: the swing is this
/// share of the free one (by a calculation with three masses, 0.75 to 1.02).
const GEARED: f32 = 0.9;
/// The points of two turns the swing's mean is taken over.
const POINTS: usize = 72;

/// Which filament a lamp has: the headlamps' (40 W), the stop lamps' and the signals' (21 W), the
/// tail lamps' (5 W).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bulb {
    Head,
    Flash,
    Tail,
}

/// The engine as it turns now.
#[derive(Clone, Copy, Debug)]
pub struct Turning<'a> {
    pub rpm: f32,
    /// What it gives at the clutch [Nm].
    pub torque: f32,
    /// Nothing but its own inertia [kg m2] on it: out of gear, or the clutch slipping.
    pub free: bool,
    pub inertia: f32,
    /// What it takes to turn [Nm]: `[0] + [1] w + [2] w^2` (`EngineParams::friction`).
    pub friction: [f32; 3],
    /// When its cylinders fire in two turns [deg].
    pub firing: &'a [f64],
}

impl<'a> Turning<'a> {
    pub fn of(e: &'a m7_physics::engine::EngineParams, rpm: f32, open: f32, free: bool) -> Self {
        // (By the throttle that acts, as the replay has it too.)
        let w = rpm as f64 * m7_physics::engine::RPM_TO_RADS;
        let torque = e.torque(w, open as f64, 1.0) as f32;
        Turning {
            rpm,
            torque,
            free,
            inertia: e.inertia as f32,
            friction: e.friction.map(|x| x as f32),
            firing: &e.firing_deg,
        }
    }

    /// Its speed, not under what an engine runs at by itself [rad/s].
    fn w(&self) -> f32 {
        self.rpm.max(SLOWEST_RPM) * std::f32::consts::TAU / 60.0
    }

    /// What it takes to turn at that speed [Nm].
    fn drag(&self) -> f32 {
        let (w, f) = (self.w(), self.friction);
        f[0] + f[1] * w + f[2] * w * w
    }
}

/// The crank's speed over two turns as the engine's strokes make it, by its energy: what the gas
/// has given up to an angle, less what the engine gives and loses evenly, is in the flywheel and
/// the pistons.
struct Swing<'a> {
    c: Crank,
    e: &'a Turning<'a>,
    /// The mean torque on the pistons [Nm].
    torque: f32,
    inlet: f32,
    /// The work of one firing and of one expansion [J].
    work: f32,
    given: f32,
    inertia: f32,
    /// The energy at angle 0 [J].
    start: f32,
}

impl<'a> Swing<'a> {
    fn new(c: Crank, e: &'a Turning<'a>) -> Self {
        let (w, n) = (e.w(), e.firing.len() as f32);
        let torque = (e.torque + e.drag()).max(0.0);
        let four_pi = 2.0 * std::f32::consts::TAU;
        let work = torque * four_pi / n;
        let mean = work / c.swept / AIR;
        let inlet = AIR * (INLET[0] + INLET[1] * mean).clamp(0.1, 1.0);
        let all = c.swept * c.squeeze / (c.squeeze - 1.0);
        let squeezed = inlet * all * (c.squeeze.powf(GAS) - 1.0) / GAS;
        let mut s = Swing {
            c,
            e,
            torque,
            inlet,
            work,
            given: work + squeezed + (AIR - inlet) * c.swept,
            inertia: (e.inertia + c.belt) / if e.free { 1.0 } else { GEARED },
            start: 0.0,
        };
        // So that the mean over time is the engine's speed. (Under load and below some 500 rpm it
        // is not: such an engine would stall, and the generator gives nothing there.)
        s.start = 0.5 * s.inertia * w * w;
        for _ in 0..4 {
            let slow = |i| 1.0 / s.at(i as f32 * 720.0 / POINTS as f32);
            let mean = POINTS as f32 / (0..POINTS).map(slow).sum::<f32>();
            s.start += 0.5 * s.inertia * (w * w - mean * mean);
        }
        s
    }

    /// The speed at an angle of the two turns [rad/s].
    fn at(&self, deg: f32) -> f32 {
        use std::f32::consts::PI;
        let (c, half) = (&self.c, 0.5 * self.c.stroke);
        let least = c.swept / (c.squeeze - 1.0);
        let all = least + c.swept;
        let (mut work, mut heavy) = (-self.torque * deg.to_radians(), self.inertia);
        for f in self.e.firing {
            let a = (deg - *f as f32).rem_euclid(720.0).to_radians();
            let (sin, cos) = a.sin_cos();
            let lean = (c.rod * c.rod - (half * sin).powi(2)).sqrt();
            // How far the piston is down, as a share, and how far it goes for each radian [m].
            let down = (half * (1.0 - cos) + c.rod - lean) / c.stroke;
            let goes = half * sin + half * half * sin * cos / lean;
            let room = least + c.swept * down;
            let intake = (self.inlet - AIR) * c.swept;
            let expanded = self.given - AIR * c.swept;
            // (Its work since angle 0: it is in its turns before the firing until then.)
            if deg < *f as f32 {
                work -= self.work;
            }
            work += if a < PI {
                let share = (1.0 - (least / room).powf(GAS)) / (1.0 - c.squeeze.powf(-GAS));
                self.given * share - AIR * c.swept * down
            } else if a < 2.0 * PI {
                expanded
            } else if a < 3.0 * PI {
                expanded + intake * down
            } else {
                let squeezing = self.inlet * all * ((all / room).powf(GAS) - 1.0) / GAS;
                expanded + intake - squeezing + AIR * c.swept * (1.0 - down)
            };
            heavy += c.piston * goes * goes;
        }
        let w = self.e.w();
        // (An engine that would stall is not followed.)
        let least = 0.1 * w;
        (2.0 * (self.start + work) / heavy)
            .max(least * least)
            .sqrt()
    }
}

impl Supply {
    /// The voltage the generator makes at this engine speed, its field as left by `field` [V].
    fn makes(&self, rpm: f32, field: f32) -> f32 {
        let bend = self.reaches * self.dies / (self.starts - self.dies);
        let excited = field * (bend + self.reaches) / (self.reaches * (bend + field));
        rpm * self.reaches / self.starts * excited
    }

    /// The part of the battery's voltage that takes its time, in the end [V].
    fn drift(&self, i: f32) -> f32 {
        let most = if i > 0.0 { self.lift } else { self.sag };
        most * i / (i.abs() + HALF_A)
    }

    /// The battery's voltage and what the generator gives (less than nothing: it takes), as it
    /// makes `made` [V] (none: parted) and `taken` [A] flows to the lamps and the coil.
    fn meet(&self, made: Option<f32>, taken: f32, drift: f32) -> (f32, f32) {
        let behind = self.rest + drift;
        let Some(made) = made else {
            return (behind - self.ohms * taken, 0.0);
        };
        // (Between two resistances; the regulator holds the current, then the voltage.)
        let gives = (made - behind + self.ohms * taken) / (self.inner + self.ohms);
        let gives = gives.min(self.amps);
        let volts = behind + self.ohms * (gives - taken);
        if volts <= self.volts {
            return (volts, gives);
        }
        (
            self.volts,
            gives - (volts - self.volts) / self.ohms.max(1e-3),
        )
    }

    /// What the lamps take at `volts` [A].
    fn lamps(&self, volts: f32) -> f32 {
        self.load * (volts.max(0.0) / BEAM_V).powf(AMPS_POWER)
    }
}

fn light_of(volts: f32) -> f32 {
    let u = (volts.max(1.0) / BEAM_V).ln();
    (LIGHT_POWER * u - LIGHT_BEND * u * u).exp()
}

/// A car's lamps as they are fed now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filament {
    drift: f32,
    /// The generator's field, as the voltage that keeps it [V].
    field: f32,
    /// The coil's current [A].
    coil: f32,
    /// Where the engine is in its two turns [deg].
    at: f32,
    /// How far its speed has wandered from the simulation's [rpm].
    wander: f32,
    seed: u32,
    /// The voltage each `Bulb`'s filament is as hot as [V].
    volts: [f32; 3],
    /// The part of it that is the firings' beat alone [V]: what the voltage is beyond an even crank's
    /// and no coil's, less the mean of that over the last two whole turns (none yet: no beat). And
    /// its sum over the two turns now going [V s], with their time so far [s].
    beat: [f32; 3],
    level: Option<f32>,
    over: [f32; 2],
    /// Their light over the last frame's time: its mean, not the last instant's, so that a beat
    /// too fast for the frames does not show as a slow one.
    light: [f32; 3],
}

impl Filament {
    /// As it is once the engine has turned so for long. Cars of different `seed` wander apart.
    pub fn settled(s: &Supply, e: &Turning, seed: u32) -> Filament {
        let first = Filament {
            drift: 0.0,
            field: s.rest,
            coil: 0.0,
            at: 0.0,
            wander: 0.0,
            seed,
            volts: [s.rest; 3],
            beat: [0.0; 3],
            level: None,
            over: [0.0; 2],
            light: [1.0; 3],
        };
        // (Five of the battery's times, the slowest here.)
        let times = (5.0 * BATTERY_S / LONGEST_S) as u32;
        (0..times).fold(first, |f, _| f.after(s, e, LONGEST_S))
    }

    /// `dt` later.
    pub fn after(mut self, s: &Supply, e: &Turning, dt: f32) -> Filament {
        // (The game's time stands still: so does the light.)
        if dt == 0.0 {
            return self;
        }
        // (A replay run backwards: the lamps go on from the picture before it, as forwards.)
        let dt = if dt >= -LONGEST_S { dt.abs() } else { dt };
        // Another moment of a replay, long before or after this one.
        if !(0.0..=LONGEST_S).contains(&dt) {
            return Filament::settled(s, e, self.seed);
        }
        // How much of the beat is shown beyond its calculated size.
        let fires = e.rpm / 120.0 * e.firing.len() as f32 * dt;
        let seen = ((LOOK_ENDS[1] - fires) / (LOOK_ENDS[1] - LOOK_ENDS[0])).clamp(0.0, 1.0);
        let look = s.crank.filter(|_| e.rpm >= SLOWEST_RPM);
        let more = look.map_or(0.0, |c| c.look - 1.0) * seen;
        let steps = (dt / STEP_S[(more > 0.0) as usize]).ceil();
        let h = dt / steps;
        let ease = |time: f32| 1.0 - (-h / time).exp();
        // Free, the engine finds back to its speed: at a fixed throttle its strokes push less as
        // it turns faster, and its friction is more.
        let (w, drag) = (e.w(), e.drag());
        let slope = drag / w + e.friction[1] + 2.0 * e.friction[2] * w;
        let inertia = e.inertia + s.crank.map_or(0.0, |c| c.belt);
        let back = ease(if e.free { inertia / slope } else { HELD_S });
        // One firing's work at idle, what the engine needs over two turns shared among them, moves
        // the speed by its share of the energy. Taken as the same work at any load (assumed): a
        // well filled cylinder burns more evenly for its size.
        let work = drag * 2.0 * std::f32::consts::TAU / e.firing.len() as f32;
        let kick = match e.free {
            true => s.uneven * work / (inertia * w) * 60.0 / std::f32::consts::TAU,
            false => 0.0,
        };
        let warms: [f32; 3] = std::array::from_fn(|i| {
            let v = (self.volts[i] / BEAM_V).max(0.3);
            ease(FILAMENT_S * BULBS[i] * v.powf(SLOWER_POWER))
        });
        // The coil's current meets the coil, and lowers the voltage behind the battery and the
        // shared wires: the whole loop is taken, or the steps would run away.
        let behind = s.shared + s.ohms;
        let loops = s.coil + behind;
        let (settles, rises) = (ease(BATTERY_S), ease(s.henry / loops));
        let follows = ease(s.field);
        let swing = s.crank.map(|c| Swing::new(c, e));
        let runs = e.rpm > 0.0;
        let mut sum = [0.0; 3];
        for _ in 0..steps as u32 {
            let turn = swing.as_ref().map_or(1.0, |x| x.at(self.at) / w);
            let rpm = ((e.rpm + self.wander) * turn).max(0.0);
            let was = self.at;
            self.at = (was + rpm * 6.0 * h) % 720.0;
            self.wander -= self.wander * back;
            // The last firing and the next, and whether one has just been.
            let ago = |x: f32| {
                let since = |a: &f64| (x - *a as f32).rem_euclid(720.0);
                e.firing.iter().map(since).fold(720.0, f32::min)
            };
            let to = |a: &f64| 720.0 - (self.at - *a as f32).rem_euclid(720.0);
            let (since, next) = (ago(self.at), e.firing.iter().map(to).fold(720.0, f32::min));
            if since < ago(was) {
                self.wander += kick * self.chance();
                self.coil = 0.0;
            }
            let lamps = s.lamps(self.volts[0]);
            let taken = lamps + self.coil;
            let made = s.makes(rpm, self.field);
            let (volts, gives) = s.meet(runs.then_some(made), taken, self.drift);
            // The field is fed by what stands at the generator: the battery, while they are joined.
            let stands = if runs { volts } else { made };
            self.field += (stands.max(LEFT_V) - self.field) * follows;
            let node = volts - s.shared * taken;
            let even = s.makes((e.rpm + self.wander).max(0.0), self.field);
            let even = s.meet(runs.then_some(even), lamps, self.drift).0 - s.shared * lamps;
            let beyond = node - even;
            self.over = [self.over[0] + beyond * h, self.over[1] + h];
            if !runs {
                (self.level, self.over) = (None, [0.0; 2]);
            } else if self.at < was {
                self.level = Some(self.over[0] / self.over[1]);
                self.over = [0.0; 2];
            }
            let beat = self.level.map_or(0.0, |x| beyond - x);
            if rpm > 0.0 && next <= s.dwell * (since + next) {
                self.coil += ((node + behind * self.coil) / loops - self.coil) * rises;
            }
            self.drift += (s.drift(gives - taken) - self.drift) * settles;
            for i in 0..3 {
                let lost = s.wire * lamps / s.load.max(1e-3);
                self.volts[i] += (node - lost - self.volts[i]) * warms[i];
                self.beat[i] += (beat - self.beat[i]) * warms[i];
                sum[i] += light_of(self.volts[i] + more * self.beat[i]);
            }
        }
        self.light = sum.map(|x| x / steps);
        self
    }

    /// A number by chance, about 0 with a standard deviation of 1.
    fn chance(&mut self) -> f32 {
        let mut one = || {
            self.seed = self
                .seed
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223);
            (self.seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5
        };
        // (Three evenly spread ones: a variance of 1/12 each.)
        2.0 * (one() + one() + one())
    }

    pub fn light(&self, s: &Supply, of: Bulb) -> Fed {
        let light = self.light[of as usize];
        // How a hot body's light at red's, green's and blue's wavelengths [m] goes with its
        // temperature (Wien's law; 0.0143879 m K).
        let u = light.max(1e-6).ln();
        let bent = (LIGHT_POWER * LIGHT_POWER - 4.0 * LIGHT_BEND * u)
            .max(0.0)
            .sqrt();
        let volts = (2.0 * u / (LIGHT_POWER + bent)).exp();
        let hot = s.kelvin * volts.powf(KELVIN_POWER);
        let cooler = 1.0 / hot.max(1.0) - 1.0 / s.kelvin;
        Fed {
            light,
            tint: [611e-9, 549e-9, 464e-9].map(|l: f32| (-0.014_387_9 / l * cooler).exp()),
        }
    }
}

/// What the feeding makes of a lamp's light: how many times as strong, and its tint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fed {
    pub light: f32,
    tint: [f32; 3],
}

impl Fed {
    /// A lamp that is always the same.
    pub const STEADY: Fed = Fed {
        light: 1.0,
        tint: [1.0; 3],
    };

    /// A colour with the tint, as bright as it was.
    pub fn tinted(&self, c: LinearRgba) -> LinearRgba {
        let bright = |r: f32, g: f32, b: f32| 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let [r, g, b] = self.tint;
        let (r, g, b) = (c.red * r, c.green * g, c.blue * b);
        let k = bright(c.red, c.green, c.blue) / bright(r, g, b).max(1e-9);
        LinearRgba::new(r * k, g * k, b * k, c.alpha)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::CarKind;

    /// La Piera's, from her file.
    fn hers() -> Supply {
        let lamps = crate::lamps::of_kind(CarKind::Piera);
        lamps.supply.expect("her file says it")
    }

    /// The same with the beat `look` times its calculated size.
    fn shown(look: f32) -> Supply {
        let crank = hers().crank.map(|c| Crank { look, ..c });
        Supply { crank, ..hers() }
    }

    /// With the beat as calculated.
    fn piera() -> Supply {
        shown(1.0)
    }

    /// The same without a beat: no coil's current, every firing alike, the crank turning evenly.
    fn calm() -> Supply {
        Supply {
            dwell: 0.0,
            uneven: 0.0,
            crank: None,
            ..piera()
        }
    }

    fn engine() -> &'static m7_physics::engine::EngineParams {
        static ENGINE: std::sync::LazyLock<m7_physics::engine::EngineParams> =
            std::sync::LazyLock::new(|| CarKind::Piera.params().engine);
        &ENGINE
    }

    /// Her engine out of gear, the throttle holding that speed.
    fn turning(rpm: f32) -> Turning<'static> {
        Turning {
            torque: 0.0,
            ..Turning::of(engine(), rpm, 0.0, true)
        }
    }

    /// Her engine pulling in gear at full throttle.
    fn pulling(rpm: f32) -> Turning<'static> {
        Turning::of(engine(), rpm, 1.0, false)
    }

    fn at(s: &Supply, rpm: f32) -> f32 {
        Filament::settled(s, &turning(rpm), 1)
            .light(s, Bulb::Head)
            .light
    }

    /// The light of each frame of `secs`, the engine turning so for long.
    fn frames(s: &Supply, e: &Turning, fps: f32, secs: f32, of: Bulb) -> Vec<f32> {
        let mut f = Filament::settled(s, e, 1);
        let mut next = || {
            f = f.after(s, e, 1.0 / fps);
            f.light(s, of).light
        };
        (0..(secs * fps) as u32).map(|_| next()).collect()
    }

    fn mean(x: &[f32]) -> f32 {
        x.iter().sum::<f32>() / x.len() as f32
    }

    /// From the least to the most, as a share of the mean [%].
    fn swing(x: &[f32]) -> f32 {
        let most = x.iter().fold(0.0_f32, |a, b| a.max(*b));
        let least = x.iter().fold(f32::MAX, |a, b| a.min(*b));
        100.0 * (most - least) / mean(x)
    }

    /// With no beat: brighter as the engine turns faster, and in the end what the regulator and the
    /// wires leave.
    #[test]
    fn the_lamps_follow_the_engine() {
        let s = calm();
        // (By hand, the engine standing: 8.0 A out of 12.3 V, 0.4 V sagged, 0.04 ohm, 0.2 ohm, 0.35 V.)
        let stands = at(&s, 0.0);
        assert!((stands - light_of(9.65)).abs() < 0.01, "{stands}");
        let all: Vec<f32> = (5..70).map(|i| at(&s, i as f32 * 100.0)).collect();
        assert!(all.windows(2).all(|w| w[1] > w[0] - 1e-3), "{all:?}");
        assert!(at(&s, 3000.0) > 1.5 * at(&s, 850.0));
    }

    /// Where the generator makes less than the battery holds, current flows back into it, and the
    /// battery keeps its field: the same speed has the same light on the way up and down. A standing
    /// one takes nothing.
    #[test]
    fn the_generator_is_joined_both_ways() {
        let s = calm();
        assert!(s.meet(Some(8.0), 9.0, 0.0).1 < 0.0);
        assert!(s.meet(Some(20.0), 9.0, 0.0).1 > 0.0);
        assert!(at(&s, 0.0) > at(&s, 850.0));
        let mut f = Filament::settled(&s, &turning(600.0), 1);
        let mut light = Vec::new();
        for up in (600..1500).chain((600..1500).rev()) {
            for _ in 0..12 {
                f = f.after(&s, &turning(up as f32), 1.0 / 60.0);
            }
            assert!(f.field > 0.8 * s.rest, "{up}: {}", f.field);
            light.push(f.light(&s, Bulb::Head).light);
        }
        let most = light.windows(2).map(|w| (w[1] - w[0]).abs());
        assert!(most.fold(0.0, f32::max) < 0.005);
        for k in 0..900 {
            assert!((light[k] - light[1799 - k]).abs() < 0.022, "{}", 600 + k);
        }
    }

    /// The engine jumps from idle to full: the light goes up without a jump, in the end to
    /// what it is there.
    #[test]
    fn the_light_comes_up_smoothly() {
        let s = calm();
        let e = turning(3000.0);
        let mut f = Filament::settled(&s, &turning(850.0), 1);
        let (first, last) = (at(&s, 850.0), at(&s, 3000.0));
        let mut was = first;
        for i in 0..1200 {
            f = f.after(&s, &e, 1.0 / 60.0);
            let now = f.light(&s, Bulb::Head).light;
            assert!(
                now >= was - 1e-3 && now - was < 0.25 * (last - first),
                "frame {i}: {was} {now}"
            );
            was = now;
        }
        assert!((was - last).abs() < 5e-3, "{was} of {last}");
        // Time that stands still changes nothing.
        assert_eq!(f.after(&s, &e, 0.0), f);
    }

    /// The crank's swing within a turn [rpm] against a separate calculation that follows the gas in
    /// the cylinders step by step (her flywheel alone, no belt; 3.6 Nm on the pistons at idle, 28
    /// at full throttle).
    #[test]
    fn the_crank_swings() {
        let c = Crank {
            belt: 0.0,
            ..piera().crank.expect("her file says it")
        };
        for (rpm, torque, want) in [
            (876.0, 3.6, 44.0),
            (1147.0, 28.0, 249.0),
            (1413.0, 28.0, 199.0),
            (2074.0, 28.0, 133.0),
            (3044.0, 28.0, 89.0),
        ] {
            let mut e = turning(rpm);
            e.torque = torque - e.drag();
            let s = Swing::new(c, &e);
            let x: Vec<f32> = (0..720)
                .map(|a| s.at(a as f32) * 60.0 / std::f32::consts::TAU)
                .collect();
            let (most, least) = (
                x.iter().cloned().fold(0.0, f32::max),
                x.iter().cloned().fold(f32::MAX, f32::min),
            );
            assert!(
                ((most - least) / want - 1.0).abs() < 0.08,
                "{rpm}: {}",
                most - least
            );
            // Slowest as a piston stands at the top to fire, then up.
            let slow = x.iter().position(|v| *v == least).unwrap() as i32 % 360;
            assert!(!(15..345).contains(&slow), "{rpm}: slowest at {slow}");
            let slowness = x.iter().map(|v| 1.0 / v).sum::<f32>() / 720.0;
            assert!((1.0 / slowness / rpm - 1.0).abs() < 0.01, "{rpm}");
        }
    }

    /// Any engine: whatever its cylinders and their firing, two turns end where they began, without a
    /// jump on the way, and their mean speed is the engine's.
    #[test]
    fn the_crank_swings_in_any_engine() {
        let c = piera().crank.expect("her file says it");
        let all: [&'static [f64]; 5] = [
            &[0.0],
            &[0.0, 270.0],
            &[100.0, 500.0],
            &[0.0, 180.0, 360.0, 540.0],
            &[0.0, 120.0, 240.0, 360.0, 480.0, 600.0],
        ];
        for firing in all {
            let e = Turning {
                firing,
                ..pulling(1500.0)
            };
            let s = Swing::new(c, &e);
            let x: Vec<f32> = (0..=720).map(|a| s.at((a as f32).min(719.99))).collect();
            assert!((x[0] / x[720] - 1.0).abs() < 1e-3, "{firing:?}");
            let jump = x.windows(2).map(|w| (w[1] / w[0] - 1.0).abs());
            let jump = jump.fold(0.0, f32::max);
            assert!(jump < 0.02, "{firing:?} {jump}");
            let slowness = x[1..].iter().map(|v| 1.0 / v).sum::<f32>() / 720.0;
            assert!((1.0 / slowness / e.w() - 1.0).abs() < 0.01, "{firing:?}");
        }
    }

    /// Another moment of a replay, earlier or much later, is seen as it was fed, not as the last one.
    #[test]
    fn another_moment_has_its_own_light() {
        let s = calm();
        let fast = Filament::settled(&s, &turning(3000.0), 1);
        for dt in [-1.0, -600.0, 600.0] {
            let now = fast.after(&s, &turning(850.0), dt).light(&s, Bulb::Head);
            assert!((now.light - at(&s, 850.0)).abs() < 0.03, "{dt}: {now:?}");
        }
    }

    /// A replay run backwards at its own pace costs what it does forwards, and ends the same.
    #[test]
    fn backwards_is_as_forwards() {
        let s = calm();
        let f = Filament::settled(&s, &turning(3000.0), 1);
        let e = turning(850.0);
        assert_eq!(f.after(&s, &e, -1.0 / 60.0), f.after(&s, &e, 1.0 / 60.0));
    }

    /// The figures a file may say do not run away, at their ends either, the beat shown at its
    /// largest too (the lamps then go all but dark between two firings).
    #[test]
    fn no_figure_runs_away() {
        for (coil, henry, shared, ohms, field, inner) in [
            (0.5, 1e-4, 1.0, 1.0, 1e-3, 0.2),
            (0.5, 1e-4, 1.0, 1.0, 1e-3, 0.01),
            (0.5, 1e-4, 1.0, 0.0, 1.0, 0.2),
            (1.0, 1e-4, 1.0, 0.4, 0.07, 0.01),
            (20.0, 1e-4, 0.0, 0.0, 1e-3, 0.2),
        ] {
            let s = Supply {
                coil,
                henry,
                shared,
                ohms,
                field,
                inner,
                ..piera()
            };
            let largest = Supply {
                crank: shown(20.0).crank,
                ..s
            };
            for e in [turning(850.0), pulling(1300.0), pulling(5000.0)] {
                let x = frames(&s, &e, 60.0, 3.0, Bulb::Tail);
                assert!(x.iter().all(|v| (1e-4..2.0).contains(v)), "{s:?} {x:?}");
                let x = frames(&largest, &e, 60.0, 3.0, Bulb::Tail);
                assert!(
                    x.iter().all(|v| (1e-7..2.5).contains(v)),
                    "{largest:?} {x:?}"
                );
            }
        }
    }

    /// With a battery that no longer holds the voltage, the lamps go up after each firing and
    /// down until the next, once a turn; with a sound one hardly.
    #[test]
    fn a_bad_battery_lets_the_crank_show() {
        let s = |ohms| Supply {
            ohms,
            dwell: 0.0,
            uneven: 0.0,
            ..piera()
        };
        let e = pulling(1300.0);
        let of = |ohms, b| swing(&frames(&s(ohms), &e, 1000.0, 1.0, b));
        let (bad, good) = (of(0.4, Bulb::Tail), of(0.01, Bulb::Tail));
        assert!(bad > 8.0 && good < 0.25 * bad, "{bad} % and {good} %");
        let x = frames(&s(0.4), &e, 1000.0, 2.0, Bulb::Tail);
        let m = mean(&x);
        let ups = x.windows(2).filter(|w| w[0] < m && w[1] >= m).count();
        assert!((42..=45).contains(&ups), "{ups} beats in 2 s at 1300 rpm");
    }

    /// The beat at idle is the coil's, once a turn, and more in the tail lamps.
    #[test]
    fn the_engine_beats_in_the_lamps() {
        let s = piera();
        let e = turning(850.0);
        let of = |s: &Supply, b| swing(&frames(s, &e, 1000.0, 1.0, b));
        let (head, tail) = (of(&s, Bulb::Head), of(&s, Bulb::Tail));
        assert!((4.0..9.0).contains(&head), "headlamps {head} %");
        assert!((9.0..17.0).contains(&tail), "tail lamps {tail} %");
        let x = frames(&s, &e, 1000.0, 2.0, Bulb::Head);
        let m = mean(&x);
        let ups = x.windows(2).filter(|w| w[0] < m && w[1] >= m).count();
        assert!((27..=30).contains(&ups), "{ups} beats in 2 s at 850 rpm");
        assert!(of(&calm(), Bulb::Tail) < 0.1);
        // Out of gear the engine wanders; in gear that is soon gone.
        let e = turning(1300.0);
        let mut f = Filament::settled(&s, &e, 1);
        let mut most: f32 = 0.0;
        for _ in 0..1200 {
            f = f.after(&s, &e, 1.0 / 60.0);
            most = most.max(f.wander.abs());
        }
        assert!((10.0..120.0).contains(&most), "{most} rpm");
        f.wander = most;
        for _ in 0..60 {
            f = f.after(&s, &Turning { free: false, ..e }, 1.0 / 60.0);
        }
        assert!(f.wander.abs() < 0.1);
        // An engine that stands still, or hardly turns: figures all the same.
        for e in [0.0, 5.0, 300.0]
            .map(turning)
            .into_iter()
            .chain([pulling(300.0)])
        {
            let x = frames(&s, &e, 60.0, 5.0, Bulb::Tail);
            assert!(x.iter().all(|v| (0.05..1.0).contains(v)), "{} rpm", e.rpm);
        }
    }

    /// A beat too fast for the frames does not come back as a slow one.
    #[test]
    fn no_false_beat() {
        let s = Supply {
            uneven: 0.0,
            ..piera()
        };
        for fps in [30.0, 60.0] {
            for rpm in [2400.0, 3000.0, 3500.0, 4500.0] {
                for (b, most) in [(Bulb::Head, 0.7), (Bulb::Tail, 2.0)] {
                    let x = swing(&frames(&s, &pulling(rpm), fps, 2.0, b));
                    assert!(x < most, "{rpm} rpm at {fps}, {b:?}: {x} %");
                }
            }
        }
    }

    /// The beat set by eye: ten times the calculated one in her file, at the same rhythm.
    #[test]
    fn the_beat_is_shown_larger() {
        assert_eq!(hers().crank.unwrap().look, 10.0);
        let still = |s| Supply { uneven: 0.0, ..s };
        let (one, ten) = (still(piera()), still(hers()));
        let e = turning(900.0);
        for b in [Bulb::Head, Bulb::Tail] {
            let of = |s| swing(&frames(s, &e, 60.0, 4.0, b));
            let more = of(&ten) / of(&one);
            assert!((8.0..11.0).contains(&more), "{b:?}: {more} times");
        }
        let x = frames(&ten, &e, 1000.0, 2.0, Bulb::Head);
        let m = mean(&x);
        let ups = x.windows(2).filter(|w| w[0] < m && w[1] >= m).count();
        assert!((29..=31).contains(&ups), "{ups} beats in 2 s at 900 rpm");
    }

    /// Shown larger, it leaves the mean light where it is: at every speed, out of gear and pulling,
    /// where the regulator begins to hold the voltage too.
    #[test]
    fn the_larger_beat_leaves_the_mean_light() {
        let still = |s| Supply { uneven: 0.0, ..s };
        let (one, ten) = (still(piera()), still(hers()));
        let mut wrong = Vec::new();
        for rpm in (600..2500).step_by(50) {
            for e in [turning(rpm as f32), pulling(rpm as f32)] {
                let of = |s| mean(&frames(s, &e, 60.0, 4.0, Bulb::Head));
                let off = 100.0 * (of(&ten) / of(&one) - 1.0);
                if off.abs() > 2.0 {
                    wrong.push(format!("{rpm} rpm, free {}: {off:.1} %", e.free));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    /// The engine stops, starts, and changes its speed by 6,000 rpm a second (faster than hers
    /// can): the larger beat makes no flash and no dip of its own, beyond the size it has at either
    /// speed.
    #[test]
    fn the_larger_beat_starts_and_stops() {
        let still = |s| Supply { uneven: 0.0, ..s };
        let (one, ten) = (still(piera()), still(hers()));
        let ends = |s: &Supply, rpm| {
            let x = frames(s, &turning(rpm), 60.0, 2.0, Bulb::Head);
            let most = x.iter().fold(0.0_f32, |a, b| a.max(*b));
            (x.iter().fold(9.0_f32, |a, b| a.min(*b)), most)
        };
        for (from, to) in [(850.0, 0.0), (0.0, 850.0), (850.0, 1900.0), (1900.0, 850.0)] {
            let mut two = [&one, &ten].map(|s| Filament::settled(s, &turning(from), 1));
            let (a, b) = (ends(&ten, from), ends(&ten, to));
            let beat = (a.1 - a.0).max(b.1 - b.0);
            for i in 0..180 {
                let by = 100.0 * i as f32;
                let rpm = match from.min(to) {
                    0.0 => to,
                    _ => to.clamp(from - by, from + by),
                };
                for (f, s) in two.iter_mut().zip([&one, &ten]) {
                    *f = f.after(s, &turning(rpm), 1.0 / 60.0);
                }
                let [x, y] = two.map(|f| f.light(&ten, Bulb::Head).light);
                assert!((x - y).abs() < beat + 0.02, "{from} to {to}, {i}: {x} {y}");
            }
        }
    }

    /// The strongest slow pulse in frames at `fps`, from 0.5 to 9 Hz, from its least to its most as a
    /// share of the mean [%]. (The frames fade in and out, or their ends would count as a pulse.)
    fn slow_pulse(x: &[f32], fps: f32) -> f32 {
        use std::f32::consts::TAU;
        let (n, m) = (x.len() as f32, mean(x));
        let at = |hz: f32| {
            let part = |(i, v): (usize, &f32)| {
                let i = i as f32;
                let fade = 0.5 - 0.5 * (TAU * i / n).cos();
                let (sin, cos) = (TAU * hz * i / fps).sin_cos();
                let d = fade * (v / m - 1.0);
                (d * cos, d * sin)
            };
            let sum = |a: (f32, f32), b: (f32, f32)| (a.0 + b.0, a.1 + b.1);
            let (c, s) = x.iter().enumerate().map(part).fold((0.0, 0.0), sum);
            800.0 * c.hypot(s) / n
        };
        (2..=36).map(|q| at(q as f32 * 0.25)).fold(0.0, f32::max)
    }

    /// Shown larger, the beat does not come back as a slow pulse, at any speed and at each of these
    /// frame rates.
    #[test]
    fn the_larger_beat_does_not_pulse_slowly() {
        let s = Supply {
            uneven: 0.0,
            ..hers()
        };
        let mut wrong = Vec::new();
        for fps in [30.0, 60.0, 120.0] {
            for rpm in (700..4600).step_by(100) {
                let x = frames(&s, &pulling(rpm as f32), fps, 4.0, Bulb::Head);
                let slow = slow_pulse(&x, fps);
                if slow > 2.0 {
                    wrong.push(format!("{rpm} rpm at {fps}: {slow:.1} %"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    /// Dimmer is yellower: more red to its blue, and as bright as the colour it is given.
    #[test]
    fn a_dim_lamp_is_yellower() {
        let s = piera();
        let c = LinearRgba::rgb(1.0, 0.644, 0.282);
        let of = |rpm| {
            let f = Filament::settled(&s, &turning(rpm), 1);
            f.light(&s, Bulb::Head).tinted(c)
        };
        let (idle, full) = (of(850.0), of(3000.0));
        assert!(idle.blue / idle.red < 0.9 * full.blue / full.red);
        assert!(
            (bevy::prelude::Luminance::luminance(&idle) - bevy::prelude::Luminance::luminance(&c))
                .abs()
                < 1e-3
        );
        assert_eq!(Fed::STEADY.tinted(c), c);
    }
}
