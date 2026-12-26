//! A record to compare within a tolerance, for the systems other than the one an exact hash
//! was recorded on (their last digits differ). Read by path from
//! `regression.rs` here and from the game's tests.
//!
//! Beside a hash of many values it keeps two averages of the same values: the plain one, and
//! one in which each value has its own weight by its place, so that values that change
//! places, or changes that cancel, show too. What is no number (counts, names, switches)
//! stays exact.
//!
//! What it cannot see: a change of one value by less than the tolerance times the number of
//! values averaged. The exact hash, on its own system, sees it.
#![allow(dead_code)] // (each test uses a part)

/// Whether this is the system the exact hashes are of.
pub const EXACT_HERE: bool = cfg!(all(target_os = "macos", target_arch = "aarch64"));

/// What is recorded: the hash of all that is no number, and the two averages.
pub type Kept = (u64, [f64; 2]);

#[derive(Clone, Debug)]
pub struct Near {
    words: u64,
    n: u64,
    sums: [f64; 2],
    /// What the sums lost to rounding, so that averages of millions of values keep their
    /// last digits.
    lost: [f64; 2],
}

impl Default for Near {
    fn default() -> Near {
        Near { words: 0xcbf2_9ce4_8422_2325, n: 0, sums: [0.0; 2], lost: [0.0; 2] }
    }
}

impl Near {
    pub fn word(&mut self, w: u64) {
        for b in w.to_le_bytes() {
            self.words = (self.words ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    pub fn f(&mut self, v: f64) {
        if !v.is_finite() {
            // (an infinity is a statement, not a measure; every NaN is one)
            return self.word(if v.is_nan() { 1 } else { v.to_bits() });
        }
        self.n += 1;
        // (the weights: 0 to 1, no two near each other alike, the same on every system)
        let w = (self.n as u32).wrapping_mul(0x9E37_79B9) as f64 / 4_294_967_296.0;
        for (k, x) in [v, v * w].into_iter().enumerate() {
            let s = self.sums[k] + x;
            self.lost[k] += if self.sums[k].abs() >= x.abs() { self.sums[k] - s + x } else { x - s + self.sums[k] };
            self.sums[k] = s;
        }
    }

    /// A text: its numbers with a decimal point as numbers, the rest exact.
    pub fn text(&mut self, s: &str) {
        for part in parts(s) {
            match part {
                Part::Number(v, _) => self.f(measure(v)),
                Part::Text(t) => t.bytes().for_each(|b| self.word(b as u64)),
            }
        }
    }

    pub fn kept(&self) -> Kept {
        let mut all = self.clone();
        all.word(self.n);
        (all.words, [0, 1].map(|k| (self.sums[k] + self.lost[k]) / self.n.max(1) as f64))
    }
}

/// A figure of a ground as it is averaged: the soils' stiffnesses, millions of Pa, in MPa, or
/// beside them the average would lose the metres' last digits.
pub fn measure(v: f64) -> f64 {
    if v.abs() > 1e4 { v * 1e-6 } else { v }
}

/// What differs between a record and what is found now, if anything beyond `tolerance` does.
pub fn differs(now: Kept, was: Kept, tolerance: f64) -> Option<String> {
    if now.0 != was.0 {
        return Some("a count, a name or a switch is another".into());
    }
    let off = (0..2).map(|k| (now.1[k] - was.1[k]).abs()).fold(0.0, |a: f64, b| if b > a || b.is_nan() { b } else { a });
    (off.is_nan() || off > tolerance).then(|| format!("the averages {:?}, recorded {:?}: {off:.2e} apart, {tolerance:.0e} allowed", now.1, was.1))
}

pub enum Part<'a> {
    /// A number written with a decimal point or an exponent, and the unit of its last digit.
    Number(f64, f64),
    Text(&'a str),
}

/// A text cut into its numbers with a decimal point or an exponent and what stands between.
pub fn parts(s: &str) -> Vec<Part<'_>> {
    let b = s.as_bytes();
    let digits = |mut i: usize| {
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        i
    };
    let (mut out, mut from, mut i) = (Vec::new(), 0, 0);
    while i < b.len() {
        let start = i;
        let whole = i + (b[i] == b'-') as usize;
        let point = digits(whole);
        if point == whole {
            i += 1;
            continue;
        }
        let after = if b.get(point) == Some(&b'.') { digits(point + 1) } else { point };
        let decimals = after.saturating_sub(point + 1);
        let end = if decimals > 0 { after } else { point };
        i = end;
        let sign = end + 1 + matches!(b.get(end + 1), Some(b'-' | b'+')) as usize;
        if matches!(b.get(end), Some(b'e' | b'E')) && digits(sign) > sign {
            i = digits(sign);
        }
        if i == point {
            continue;
        }
        let power: i32 = if i > end { s[end + 1..i].parse().unwrap() } else { 0 };
        out.push(Part::Text(&s[from..start]));
        out.push(Part::Number(s[start..i].parse().unwrap(), 10f64.powi(power - decimals as i32)));
        from = i;
    }
    out.push(Part::Text(&s[from..]));
    out
}

/// Whether two printed lines say the same: the same words and whole numbers, each number with
/// a decimal point no more than one unit of its last digit away.
pub fn lines_agree(a: &str, b: &str) -> bool {
    let (a, b) = (parts(a), parts(b));
    a.len() == b.len()
        && a.iter().zip(&b).all(|p| match p {
            (Part::Text(x), Part::Text(y)) => x == y,
            (Part::Number(x, u), Part::Number(y, v)) => (u / v - 1.0).abs() < 1e-9 && (x - y).abs() <= 1.001 * u,
            _ => false,
        })
}
