//! One mark a tyre leaves on the ground, as the list of changes keeps it (`changes`) and the
//! game draws it (`effects`).

use bevy::math::DVec3;

/// One mark: a strip from `a` to `b` on the ground (world coordinates, f64, so they stay
/// exact wherever the render origin goes), `half` its half width [m], drawn in `colour`
/// (sRGB with opacity) as one band or, for gravel, as `lines` thin lines across it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub a: DVec3,
    pub b: DVec3,
    pub half: f64,
    pub colour: [f32; 4],
    pub lines: u8,
    /// A print on loose ground: drawn lit, as the ground is (a rubber mark is unlit under
    /// the painted sky, lit under the real sky: `setup_effects`).
    pub print: bool,
}

impl Mark {
    /// Quads drawn (the count the caps hold).
    pub fn quads(&self) -> usize {
        self.lines.max(1) as usize
    }

    /// Each quad's corners: a − side, a + side, b + side, b − side, with side across the
    /// strip on the ground (the arithmetic the rubber marks always used).
    pub fn corners(&self, mut f: impl FnMut([DVec3; 4])) {
        let d = self.b - self.a;
        let len = d.length();
        if !(len > 1e-9) {
            return;
        }
        let dir = d / len;
        let across = DVec3::new(-dir.z, 0.0, dir.x);
        if self.lines <= 1 {
            let side = across * self.half;
            f([self.a - side, self.a + side, self.b + side, self.b - side]);
            return;
        }
        // Lines: a fifth of the width each, spread evenly over it.
        let n = self.lines as f64;
        let w = self.half * 0.2;
        for k in 0..self.lines {
            let c = across * (self.half * ((2.0 * k as f64 + 1.0) / n - 1.0));
            let side = across * w;
            f([
                self.a + c - side,
                self.a + c + side,
                self.b + c + side,
                self.b + c - side,
            ]);
        }
    }
}
