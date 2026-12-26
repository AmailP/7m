//! Shapes in plan: a window of a grid's nodes, rings filled on it, walks along lines.

pub type P2 = [f64; 2];

pub fn dist(a: P2, b: P2) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1]];
    (d[0] * d[0] + d[1] * d[1]).sqrt()
}

/// The map's points [cm] in metres.
pub fn metres(p: &[[i32; 2]]) -> Vec<P2> {
    p.iter().map(|p| p.map(|v| v as f64 * 0.01)).collect()
}

pub fn rings(r: &[Vec<[i32; 2]>]) -> Vec<Vec<P2>> {
    r.iter().map(|r| metres(r)).collect()
}

/// A window of a grid over the frame: node (i0 + i, k0 + k) lies at (that + `off`) x `cell`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Win {
    pub i0: i64,
    pub k0: i64,
    pub ni: usize,
    pub nk: usize,
    pub cell: f64,
    pub off: f64,
}

impl Win {
    /// The window whose nodes hold the box [x0, x1, z0, z1], its first node's numbers whole
    /// multiples of `block`.
    pub fn over(b: [f64; 4], cell: f64, off: f64, block: i64) -> Win {
        let lo = |v: f64| ((v / cell - off).floor() as i64).div_euclid(block) * block;
        let hi = |v: f64| ((v / cell - off).ceil() as i64).div_euclid(block) * block + block;
        let (i0, k0) = (lo(b[0]), lo(b[2]));
        Win { i0, k0, ni: (hi(b[1]) - i0) as usize, nk: (hi(b[3]) - k0) as usize, cell, off }
    }

    pub fn len(&self) -> usize {
        self.ni * self.nk
    }

    /// The numbers on the frame of its node `n`, row by row.
    pub fn node(&self, n: usize) -> (i64, i64) {
        (self.i0 + (n % self.ni) as i64, self.k0 + (n / self.ni) as i64)
    }

    pub fn place(&self, n: usize) -> P2 {
        let (i, k) = self.node(n);
        [(i as f64 + self.off) * self.cell, (k as f64 + self.off) * self.cell]
    }

    pub fn index(&self, i: i64, k: i64) -> Option<usize> {
        let (a, b) = (i - self.i0, k - self.k0);
        (a >= 0 && b >= 0 && a < self.ni as i64 && b < self.nk as i64).then(|| b as usize * self.ni + a as usize)
    }

    pub fn nearest(&self, p: P2) -> Option<usize> {
        self.index((p[0] / self.cell - self.off).round() as i64, (p[1] / self.cell - self.off).round() as i64)
    }

    /// The up to four nodes beside node `n`.
    pub fn beside(&self, n: usize, mut f: impl FnMut(usize)) {
        let (i, k) = (n % self.ni, n / self.ni);
        if i > 0 {
            f(n - 1);
        }
        if i + 1 < self.ni {
            f(n + 1);
        }
        if k > 0 {
            f(n - self.ni);
        }
        if k + 1 < self.nk {
            f(n + self.ni);
        }
    }

    /// Distances spread from the nodes that have one: each node's the least of its
    /// neighbours' and the step to them (steps along, across and diagonal: up to 8 % long).
    pub fn spread(&self, d: &mut [f32]) {
        let (one, two) = (self.cell as f32, self.cell as f32 * std::f32::consts::SQRT_2);
        let (ni, nk) = (self.ni as i64, self.nk as i64);
        let mut pass = |n: i64, back: i64| {
            let (i, k) = (n % ni, n / ni);
            let mut v = d[n as usize];
            for (di, dk, s) in [(-1, 0, one), (-1, -1, two), (0, -1, one), (1, -1, two)] {
                let (a, b) = (i + di * back, k + dk * back);
                if a >= 0 && b >= 0 && a < ni && b < nk {
                    v = v.min(d[(b * ni + a) as usize] + s);
                }
            }
            d[n as usize] = v;
        };
        (0..ni * nk).for_each(|n| pass(n, 1));
        (0..ni * nk).rev().for_each(|n| pass(n, -1));
    }
}

/// `f` with every node of `w` inside an odd number of `rings`.
pub fn fill(rings: &[Vec<P2>], w: &Win, mut f: impl FnMut(usize)) {
    let mut rows: Vec<Vec<f64>> = Vec::new();
    let at = |v: f64| v / w.cell - w.off;
    let (mut lo, mut hi) = (i64::MAX, i64::MIN);
    for p in rings.iter().flatten() {
        lo = lo.min(at(p[1]).floor() as i64);
        hi = hi.max(at(p[1]).ceil() as i64);
    }
    (lo, hi) = (lo.max(w.k0), hi.min(w.k0 + w.nk as i64 - 1));
    if lo > hi {
        return;
    }
    rows.resize((hi - lo + 1) as usize, Vec::new());
    for r in rings.iter().filter(|r| r.len() >= 3) {
        for i in 0..r.len() {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            let (a, b) = if a[1] <= b[1] { (a, b) } else { (b, a) };
            // (a node on a line is above it: a corner is crossed once)
            let (za, zb) = (at(a[1]), at(b[1]));
            for k in (za.ceil() as i64).max(lo)..=(zb.ceil() as i64 - 1).min(hi) {
                rows[(k - lo) as usize].push(at(a[0] + (b[0] - a[0]) * (k as f64 - za) / (zb - za)));
            }
        }
    }
    for (row, k) in rows.iter_mut().zip(lo..) {
        row.sort_by(f64::total_cmp);
        for x in row.chunks_exact(2) {
            for i in (x[0].ceil() as i64).max(w.i0)..=(x[1].ceil() as i64 - 1).min(w.i0 + w.ni as i64 - 1) {
                f(((k - w.k0) * w.ni as i64 + i - w.i0) as usize);
            }
        }
    }
}

pub fn inside(ring: &[P2], p: P2) -> bool {
    let mut odd = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            odd = !odd;
        }
    }
    odd
}

/// The distance from `p` to the piece from `a` to `b`.
pub fn to_piece(p: P2, a: P2, b: P2) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-12)).clamp(0.0, 1.0);
    dist(p, [a[0] + t * d[0], a[1] + t * d[1]])
}

pub fn bounds<'a>(pts: impl IntoIterator<Item = &'a P2>) -> [f64; 4] {
    pts.into_iter().fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])])
}

/// A line's own points with more between them, none further apart than `step`.
pub fn split(pts: &[P2], step: f64) -> Vec<P2> {
    let mut out: Vec<P2> = pts.first().copied().into_iter().collect();
    for w in pts.windows(2) {
        let n = (dist(w[0], w[1]) / step).ceil().max(1.0);
        out.extend((1..=n as usize).map(|k| [0, 1].map(|d| w[0][d] + (w[1][d] - w[0][d]) * k as f64 / n)));
    }
    out.dedup_by(|a, b| dist(*a, *b) < 0.02);
    out
}

/// `f` with the points of a line every `step` or less, and its direction there.
pub fn along(pts: &[P2], step: f64, mut f: impl FnMut(P2, P2)) {
    for w in pts.windows(2) {
        let l = dist(w[0], w[1]);
        if l < 1e-9 {
            continue;
        }
        let d = [(w[1][0] - w[0][0]) / l, (w[1][1] - w[0][1]) / l];
        let n = (l / step).ceil();
        (0..=n as usize).for_each(|k| f([0, 1].map(|a| w[0][a] + d[a] * l * k as f64 / n), d));
    }
}

/// The nodes of `w` on the water side of the coast's lines (the map has the land on their
/// left): those that are `low` and joined to it without crossing a line.
pub fn seaward(w: &Win, coast: &[Vec<P2>], low: impl Fn(usize) -> bool) -> Vec<bool> {
    let (mut shore, mut sea) = (vec![false; w.len()], vec![false; w.len()]);
    let mut next = Vec::new();
    for l in coast {
        along(l, 0.5 * w.cell, |p, _| {
            if let Some(n) = w.nearest(p) {
                shore[n] = true;
            }
        });
        along(l, 2.0 * w.cell, |p, d| next.extend(w.nearest([p[0] - 1.5 * w.cell * d[1], p[1] + 1.5 * w.cell * d[0]])));
    }
    while let Some(n) = next.pop() {
        if sea[n] || shore[n] || !low(n) {
            continue;
        }
        sea[n] = true;
        w.beside(n, |m| next.push(m));
    }
    sea
}

/// Numbers drawn from a thing's own number: the same in every brick that holds it
/// (splitmix64).
pub struct Draw(pub u64);

impl Draw {
    pub fn of(words: [i64; 3]) -> Draw {
        let mut d = Draw(words.iter().fold(0x5EED, |h: u64, w| (h ^ *w as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29)));
        d.next();
        d
    }

    /// 0 to 1.
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn pick<T: Copy>(&mut self, v: &[T]) -> T {
        v[((self.next() * v.len() as f64) as usize).min(v.len() - 1)]
    }
}
