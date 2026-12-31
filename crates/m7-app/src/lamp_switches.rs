//! A car's lamp switches and its turn signal's stalk, as the driver works them and the simulated car
//! keeps them (`SimCar::lamps`). What the lamps look like and light is in `lamps`.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub const NAMES: [&str; 2] = ["left", "right"];

    pub fn parse(s: &str) -> Option<Side> {
        [Side::Left, Side::Right]
            .into_iter()
            .zip(Self::NAMES)
            .find_map(|(side, n)| (n == s).then_some(side))
    }

    /// -1 left, 1 right: the model's Z and the steering's sign.
    pub fn sign(self) -> f32 {
        match self {
            Side::Left => -1.0,
            Side::Right => 1.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Signal {
    side: Side,
    /// Since it was put on [s].
    on_for: f32,
    /// The steering wheel has set the cam.
    set: bool,
}

/// A car's lamp switches and its turn signal's stalk.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Switches {
    pub on: bool,
    /// Which beam; it stays where it is put while the lamps are off.
    pub high: bool,
    signal: Option<Signal>,
}

impl Switches {
    pub const NAMES: [&str; 3] = ["off", "low", "high"];

    pub fn parse(s: &str) -> Option<Switches> {
        let k = Self::NAMES.iter().position(|n| *n == s)?;
        Some(Switches {
            on: k > 0,
            high: k == 2,
            signal: None,
        })
    }

    /// As `--lights` takes them.
    pub fn name(&self) -> &'static str {
        Self::NAMES[if self.on { 1 + self.high as usize } else { 0 }]
    }

    /// The turn signal that is on, as `--signal` takes it.
    pub fn signalling(&self) -> Option<&'static str> {
        self.signal.map(|s| match s.side {
            Side::Left => Side::NAMES[0],
            Side::Right => Side::NAMES[1],
        })
    }

    /// The one key's way round: off, low, high.
    pub fn step(&mut self) {
        (self.on, self.high) = match (self.on, self.high) {
            (false, _) => (true, false),
            (true, false) => (true, true),
            (true, true) => (false, false),
        };
    }

    /// The stalk pushed to `side`: from there, off.
    pub fn push(&mut self, side: Side) {
        self.signal = match self.signal {
            Some(s) if s.side == side => None,
            _ => Some(Signal {
                side,
                on_for: 0.0,
                set: false,
            }),
        };
    }

    /// `dt` later, the steering wheel at `wheel_deg` (right positive). The stalk's cam: turned `set` into
    /// the bend it is set, and back within `free` it lets the stalk go [deg].
    pub fn tick(&mut self, dt: f32, wheel_deg: f32, [set, free]: [f32; 2]) {
        let Some(s) = &mut self.signal else { return };
        s.on_for += dt;
        let into = wheel_deg * s.side.sign();
        s.set |= into >= set;
        if s.set && into <= free {
            self.signal = None;
        }
    }

    /// Whether the turn signal is on to `side`, lit or between two flashes.
    pub fn to(&self, side: Side) -> bool {
        self.signal.is_some_and(|s| s.side == side)
    }

    /// Whether `side`'s turn signals are lit now in the car's rhythm (each flash begins lit).
    pub fn flash(&self, side: Side, of: Flash) -> bool {
        self.signal
            .is_some_and(|s| s.side == side && (s.on_for * of.hz).fract() < of.lit)
    }
}

/// A car's turn signals' rhythm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flash {
    /// Flashes a second.
    pub hz: f32,
    /// The lit share of each, at its start.
    pub lit: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_goes_round() {
        let mut s = Switches::default();
        for want in ["low", "high", "off"] {
            s.step();
            assert_eq!(s, Switches::parse(want).unwrap(), "{want}");
            assert_eq!(s.name(), want);
        }
        assert_eq!(Switches::parse("on"), None);
    }

    #[test]
    fn the_stalk_flashes_and_comes_back_after_the_bend() {
        let f = Flash { hz: 1.5, lit: 0.5 };
        // (the game's own)
        let cam = [crate::lamp_file::lamps().set, crate::lamp_file::lamps().free];
        let mut s = Switches::default();
        s.push(Side::Left);
        assert!(s.flash(Side::Left, f) && !s.flash(Side::Right, f));
        assert_eq!(s.signalling(), Some("left"));
        // Half a flash later it is dark, a whole one later lit.
        s.tick(0.5 / f.hz + 0.01, 0.0, cam);
        assert!(!s.flash(Side::Left, f));
        s.tick(0.5 / f.hz, 0.0, cam);
        assert!(s.flash(Side::Left, f));
        // A lane's worth of steering, or the wrong way: it stays.
        for wheel in [-30.0, 0.0, 200.0, 0.0] {
            s.tick(0.0, wheel, cam);
            assert!(s.signal.is_some(), "{wheel}");
        }
        // Into the bend and straight again: it goes.
        s.tick(0.0, -90.0, cam);
        s.tick(0.0, -20.0, cam);
        assert!(s.signal.is_some());
        s.tick(0.0, -10.0, cam);
        assert!(s.signal.is_none());
        // Pushed twice: off; pushed the other way: across.
        s.push(Side::Left);
        s.push(Side::Right);
        assert!(s.flash(Side::Right, f) && !s.flash(Side::Left, f));
        s.push(Side::Right);
        assert!(s.signal.is_none());
    }
}
