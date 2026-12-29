//! Controller response curves: how far a stick, trigger, wheel or pedal travels versus how
//! much it asks for, like the curves tool of a photo editor.
//!
//! Each driving control (steering, throttle, brake) has a `max` (output at full travel) and
//! a `curve` (shape, 0 linear .. 1 strongly progressive). The output is
//! `max * shape(x)`, `shape(x) = ((1 + k)^x - 1) / k` with `k = 100^curve - 1`: 0 -> 0,
//! 1 -> 1, monotone, and exactly linear at `curve` 0 (the limit of k -> 0). Steering is
//! mirrored about the centre. `curve` 0.5 is k = 9 (half travel 24 %, three quarters 51 %),
//! the gamepad's default; bound wheels and pedals default to linear, but for a wheel with
//! defaults of its own (`wheel::defaults_of`).
//!
//! Saved in `controls.json` under `"response"`: `{"gamepad": {...}, "devices": {name: {...}}}`,
//! each `{"steer": {"max", "curve"}, "throttle": {...}, "brake": {...}}`.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// Gamepad default shape (k = 9).
pub const PAD_CURVE: f64 = 0.5;
pub const MAX_MIN: f64 = 0.1;

/// Slider position (0..1) to the steepness k of the exponential: 0 -> 0 (linear),
/// 0.25 -> 2.16, 0.5 -> 9, 0.75 -> 30.6, 1 -> 99.
pub fn curve_k(curve: f64) -> f64 {
    100f64.powf(curve.clamp(0.0, 1.0)) - 1.0
}

/// The normalised shape for a travel `x` in 0..1: ((1 + k)^x - 1) / k, `x` when k is 0.
pub fn shape(x: f64, curve: f64) -> f64 {
    let x = if x.is_finite() {
        x.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let k = curve_k(curve);
    if k < 1e-9 {
        return x;
    }
    // expm1 / ln1p keep it accurate (and smoothly linear) for small k.
    ((x * k.ln_1p()).exp_m1() / k).clamp(0.0, 1.0)
}

/// Inverse of `shape`: the travel 0..1 that gives `y` (0..1) with this `curve`.
pub fn unshape(y: f64, curve: f64) -> f64 {
    let y = if y.is_finite() {
        y.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let k = curve_k(curve);
    if k < 1e-9 {
        return y;
    }
    ((y * k).ln_1p() / k.ln_1p()).clamp(0.0, 1.0)
}

/// Response of one control.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curve {
    /// Output at full travel, 0.1..1.
    pub max: f64,
    /// Shape, 0 (linear) .. 1 (strongly progressive).
    pub curve: f64,
}

impl Curve {
    pub const LINEAR: Curve = Curve {
        max: 1.0,
        curve: 0.0,
    };
    pub const PAD: Curve = Curve {
        max: 1.0,
        curve: PAD_CURVE,
    };

    /// Travel 0..1 -> output 0..max.
    pub fn apply(&self, x: f64) -> f64 {
        self.max.clamp(MAX_MIN, 1.0) * shape(x, self.curve)
    }

    /// Signed travel −1..1 (steering), mirrored about the centre.
    pub fn apply_signed(&self, x: f64) -> f64 {
        if x == 0.0 || !x.is_finite() {
            return 0.0;
        }
        self.apply(x.abs()).copysign(x)
    }

    fn clamped(self) -> Curve {
        let f = |v: f64, d: f64| if v.is_finite() { v } else { d };
        Curve {
            max: f(self.max, 1.0).clamp(MAX_MIN, 1.0),
            curve: f(self.curve, 0.0).clamp(0.0, 1.0),
        }
    }

    fn to_json(self) -> Value {
        json!({"max": self.max, "curve": self.curve})
    }

    fn from_json(v: Option<&Value>, d: Curve) -> Curve {
        let Some(v) = v else { return d };
        let f = |k: &str, d: f64| v.get(k).and_then(|x| x.as_f64()).unwrap_or(d);
        Curve {
            max: f("max", d.max),
            curve: f("curve", d.curve),
        }
        .clamped()
    }
}

/// Which driving control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Steer,
    Throttle,
    Brake,
}

impl Control {
    pub const ALL: [Control; 3] = [Control::Steer, Control::Throttle, Control::Brake];

    pub fn key(self) -> &'static str {
        match self {
            Control::Steer => "steer",
            Control::Throttle => "throttle",
            Control::Brake => "brake",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Control::Steer => "Steering",
            Control::Throttle => "Throttle",
            Control::Brake => "Brake",
        }
    }

    pub fn idx(self) -> usize {
        self as usize
    }
}

/// Responses of the three driving controls of one device.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Response {
    pub curves: [Curve; 3],
}

impl Response {
    /// Gamepad: progressive (k = 9) on all three, full output.
    pub const PAD: Response = Response {
        curves: [Curve::PAD; 3],
    };
    /// Wheel and pedals: linear, full output.
    pub const LINEAR: Response = Response {
        curves: [Curve::LINEAR; 3],
    };

    pub fn get(&self, c: Control) -> Curve {
        self.curves[c.idx()]
    }

    pub fn get_mut(&mut self, c: Control) -> &mut Curve {
        &mut self.curves[c.idx()]
    }

    fn to_json(self) -> Value {
        Value::Object(
            Control::ALL
                .iter()
                .map(|c| (c.key().to_string(), self.get(*c).to_json()))
                .collect(),
        )
    }

    fn from_json(v: &Value, d: Response) -> Response {
        let mut r = d;
        for c in Control::ALL {
            r.curves[c.idx()] = Curve::from_json(v.get(c.key()), d.get(c));
        }
        r
    }
}

/// What the Response section edits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Gamepad,
    Device(String),
}

/// Responses for the plain gamepad and for each bound device (by device name).
#[derive(Clone, Debug, PartialEq)]
pub struct ResponseSet {
    pub gamepad: Response,
    pub devices: BTreeMap<String, Response>,
    /// Bound devices whose default is not linear (`wheel::defaults_of`), by name; not saved.
    pub defaults: BTreeMap<String, Response>,
}

impl Default for ResponseSet {
    fn default() -> Self {
        ResponseSet {
            gamepad: Response::PAD,
            devices: BTreeMap::new(),
            defaults: BTreeMap::new(),
        }
    }
}

impl ResponseSet {
    /// Response of a bound device (its default until edited).
    pub fn device(&self, name: &str) -> Response {
        let edited = self.devices.get(name).copied();
        edited.unwrap_or_else(|| self.device_default(name))
    }

    /// A bound device's default: linear, but for the wheels that have one of their own.
    fn device_default(&self, name: &str) -> Response {
        self.defaults.get(name).copied().unwrap_or(Response::LINEAR)
    }

    pub fn get(&self, t: &Target) -> Response {
        match t {
            Target::Gamepad => self.gamepad,
            Target::Device(n) => self.device(n),
        }
    }

    pub fn set(&mut self, t: &Target, r: Response) {
        match t {
            Target::Gamepad => self.gamepad = r,
            Target::Device(n) => {
                self.devices.insert(n.clone(), r);
            }
        }
    }

    /// Back to the default (`default_for`).
    pub fn reset(&mut self, t: &Target) {
        match t {
            Target::Gamepad => self.gamepad = Response::PAD,
            Target::Device(n) => {
                self.devices.remove(n);
            }
        }
    }

    pub fn default_for(&self, t: &Target) -> Response {
        match t {
            Target::Gamepad => Response::PAD,
            Target::Device(n) => self.device_default(n),
        }
    }

    pub fn to_json(&self) -> Value {
        let devs: Map<String, Value> = self
            .devices
            .iter()
            .map(|(k, r)| (k.clone(), r.to_json()))
            .collect();
        json!({"gamepad": self.gamepad.to_json(), "devices": devs})
    }

    /// From the `"response"` value; missing parts take their defaults.
    pub fn from_json(v: &Value) -> ResponseSet {
        let mut s = ResponseSet::default();
        if let Some(g) = v.get("gamepad") {
            s.gamepad = Response::from_json(g, Response::PAD);
        }
        if let Some(m) = v.get("devices").and_then(|d| d.as_object()) {
            for (name, r) in m {
                s.devices
                    .insert(name.clone(), Response::from_json(r, Response::LINEAR));
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_pad_curve_reproduces_k9() {
        let c = Curve::PAD;
        assert!((curve_k(PAD_CURVE) - 9.0).abs() < 1e-12);
        assert_eq!(c.apply(0.0), 0.0);
        assert!((c.apply(1.0) - 1.0).abs() < 1e-12);
        assert!((c.apply(0.5) - 0.2403).abs() < 1e-4, "{}", c.apply(0.5));
        assert!((c.apply(0.75) - 0.5137).abs() < 1e-4, "{}", c.apply(0.75));
        // Same as the closed form ((1 + 9)^x - 1) / 9.
        for i in 0..=20 {
            let x = i as f64 / 20.0;
            assert!((c.apply(x) - (10f64.powf(x) - 1.0) / 9.0).abs() < 1e-12);
        }
    }

    #[test]
    fn curve_zero_is_linear_and_degrades_smoothly() {
        for i in 0..=20 {
            let x = i as f64 / 20.0;
            assert_eq!(shape(x, 0.0), x);
            // Tiny k: still (numerically) linear, no division blow-up.
            assert!((shape(x, 1e-12) - x).abs() < 1e-9);
            assert!((shape(x, 1e-4) - x).abs() < 1e-3);
        }
        for c in [0.0, 1e-12, 0.25, 0.5, 1.0] {
            for i in 0..=20 {
                let x = i as f64 / 20.0;
                assert!(
                    (unshape(shape(x, c), c) - x).abs() < 1e-9,
                    "curve {c} at {x}"
                );
            }
        }
        assert_eq!(shape(f64::NAN, 0.5), 0.0);
        assert_eq!(shape(2.0, 0.5), 1.0);
        assert_eq!(shape(-1.0, 0.5), 0.0);
    }

    #[test]
    fn monotone_for_all_slider_values() {
        for ci in 0..=100 {
            let c = ci as f64 / 100.0;
            assert_eq!(shape(0.0, c), 0.0);
            assert!((shape(1.0, c) - 1.0).abs() < 1e-12);
            let mut last = 0.0;
            for i in 1..=200 {
                let x = i as f64 / 200.0;
                let y = shape(x, c);
                assert!(y > last, "curve {c} not increasing at {x}");
                assert!(y <= x + 1e-12, "curve {c} above the diagonal at {x}");
                last = y;
            }
            // Steeper slider, lower curve.
            if ci > 0 {
                assert!(shape(0.5, c) < shape(0.5, c - 0.01));
            }
        }
    }

    #[test]
    fn max_scales_and_signed_is_symmetric() {
        let c = Curve {
            max: 0.6,
            curve: 0.3,
        };
        assert!((c.apply(1.0) - 0.6).abs() < 1e-12);
        assert!((c.apply(0.5) - 0.6 * shape(0.5, 0.3)).abs() < 1e-12);
        for i in 0..=10 {
            let x = i as f64 / 10.0;
            assert_eq!(c.apply_signed(-x), -c.apply_signed(x));
            assert_eq!(c.apply_signed(x), c.apply(x));
        }
        assert_eq!(c.apply_signed(0.0), 0.0);
        // Out-of-range max is clamped.
        assert!(
            (Curve {
                max: 5.0,
                curve: 0.0
            }
            .apply(1.0)
                - 1.0)
                .abs()
                < 1e-12
        );
        assert!(
            (Curve {
                max: 0.0,
                curve: 0.0
            }
            .apply(1.0)
                - MAX_MIN)
                .abs()
                < 1e-12
        );
    }

    #[test]
    fn json_defaults_and_round_trip() {
        // Missing everything: defaults; a device without an entry is linear.
        let s = ResponseSet::from_json(&json!({}));
        assert_eq!(s, ResponseSet::default());
        assert_eq!(s.gamepad, Response::PAD);
        assert_eq!(s.device("Any Wheel"), Response::LINEAR);
        // Partial entries keep the rest at the defaults; out-of-range values are clamped.
        let s = ResponseSet::from_json(
            &json!({"gamepad": {"brake": {"max": 0.7}}, "devices": {"W": {"steer": {"curve": 3.0}}}}),
        );
        assert_eq!(
            s.gamepad.get(Control::Brake),
            Curve {
                max: 0.7,
                curve: PAD_CURVE
            }
        );
        assert_eq!(s.gamepad.get(Control::Steer), Curve::PAD);
        assert_eq!(
            s.device("W").get(Control::Steer),
            Curve {
                max: 1.0,
                curve: 1.0
            }
        );
        assert_eq!(s.device("W").get(Control::Throttle), Curve::LINEAR);
        let back = ResponseSet::from_json(&s.to_json());
        assert_eq!(back, s);
        let mut s = back;
        s.reset(&Target::Device("W".into()));
        s.reset(&Target::Gamepad);
        assert_eq!(s, ResponseSet::default());
    }
}
