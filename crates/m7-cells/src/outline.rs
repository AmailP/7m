//! An outline on the earth as its corners in turn, the last joined to the first: latitude and
//! longitude in 1e-7 degree, so that what lies in it is worked out in whole numbers and is the
//! same in every frame. A side is straight in latitude and longitude.

/// Latitude and longitude [1e-7 degree].
pub type Corner = [i32; 2];

/// Which side of the line a to b `p` is on: 0 on it.
fn side(a: Corner, b: Corner, p: Corner) -> i128 {
    let d = |q: Corner, k: usize| q[k] as i128 - a[k] as i128;
    (d(b, 0) * d(p, 1) - d(b, 1) * d(p, 0)).signum()
}

/// Is `p`, on the line through a and b, between them?
fn between(a: Corner, b: Corner, p: Corner) -> bool {
    (0..2).all(|k| (a[k].min(b[k])..=a[k].max(b[k])).contains(&p[k]))
}

/// Do the sides a to b and c to d have a point in common?
fn meet(a: Corner, b: Corner, c: Corner, d: Corner) -> bool {
    let on = |a, b, p| side(a, b, p) == 0 && between(a, b, p);
    side(a, b, c) * side(a, b, d) < 0 && side(c, d, a) * side(c, d, b) < 0 || on(a, b, c) || on(a, b, d) || on(c, d, a) || on(c, d, b)
}

/// Is this a latitude and a longitude?
pub fn on_earth(p: Corner) -> bool {
    p[0].unsigned_abs() <= 900_000_000 && p[1].unsigned_abs() <= 1_800_000_000
}

/// What is wrong with an outline, in words; None: it goes round one piece of ground.
pub fn fault(ring: &[Corner]) -> Option<String> {
    let n = ring.len();
    if n < 3 {
        return Some(format!("an outline of {n} corners"));
    }
    if let Some(p) = ring.iter().find(|p| !on_earth(**p)) {
        return Some(format!("a corner that is no place on the earth: {}", words(*p)));
    }
    let at = |i: usize| ring[i % n];
    if let Some(i) = (0..n).find(|i| at(*i) == at(i + 1)) {
        return Some(format!("a corner that stands twice in turn: {}", words(at(i))));
    }
    for i in 0..n {
        let (a, b, c) = (at(i), at(i + 1), at(i + 2));
        // (the next side has one corner in common with this one, and may only not run back over it)
        if side(a, b, c) == 0 && (between(a, b, c) || between(b, c, a)) {
            return Some(format!("an outline that runs back over itself at {}", words(b)));
        }
    }
    for i in 0..n {
        let (a, b) = (at(i), at(i + 1));
        for j in i + 2..n {
            if (i, j) != (0, n - 1) && meet(a, b, at(j), at(j + 1)) {
                return Some(format!("an outline that meets itself, between {} and {}", words(a), words(b)));
            }
        }
    }
    None
}

/// Does one of two outlines lie over the other, or touch it?
pub fn over(a: &[Corner], b: &[Corner]) -> bool {
    let sides = |r: &[Corner]| -> Vec<[Corner; 2]> { (0..r.len()).map(|i| [r[i], r[(i + 1) % r.len()]]).collect() };
    let met = sides(a).iter().any(|s| sides(b).iter().any(|t| meet(s[0], s[1], t[0], t[1])));
    met || a.first().is_some_and(|p| holds(b, *p)) || b.first().is_some_and(|p| holds(a, *p))
}

/// Is `p` inside?
pub fn holds(ring: &[Corner], p: Corner) -> bool {
    let mut inside = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let (lo, hi) = if a[0] < b[0] { (a, b) } else { (b, a) };
        inside ^= (lo[0] > p[0]) != (hi[0] > p[0]) && side(lo, hi, p) < 0;
    }
    inside
}

/// A corner in degrees.
pub fn words(p: Corner) -> String {
    format!("{:.7}, {:.7}", p[0] as f64 / 1e7, p[1] as f64 / 1e7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_is_inside_wherever_the_outline_begins_and_whichever_way_it_runs() {
        // An L, west of Greenwich: latitude up, longitude to the right.
        let l = [[0, -100], [0, -60], [20, -60], [20, -80], [40, -80], [40, -100]];
        for from in 0..l.len() {
            let mut r = l.to_vec();
            r.rotate_left(from);
            for _ in 0..2 {
                assert_eq!(fault(&r), None);
                for (p, is) in [([10, -70], true), ([30, -90], true), ([30, -70], false), ([10, -110], false), ([10, -50], false), ([20, -90], true), ([-1, -90], false), ([41, -90], false)] {
                    assert_eq!(holds(&r, p), is, "{p:?} from {from}");
                }
                r.reverse();
            }
        }
        // A slanting side, and the whole earth's numbers.
        let t = [[-900_000_000, -1_800_000_000], [900_000_000, -1_800_000_000], [900_000_000, 1_800_000_000]];
        assert_eq!(fault(&t), None);
        assert!(holds(&t, [1, 0]) && !holds(&t, [-1, 0]));
    }

    #[test]
    fn a_broken_outline_is_named() {
        for (r, what) in [
            (&[[0, 0], [0, 9]][..], "of 2 corners"),
            (&[[0, 0], [0, 9], [0, 9], [9, 9]], "twice in turn"),
            (&[[0, 0], [0, 9], [9, 9], [0, 0]], "twice in turn"),
            (&[[0, 0], [0, 9], [0, 5]], "back over itself"),
            (&[[0, 0], [0, 9], [9, 9], [0, 9], [-9, 5]], "back over itself"),
            // A bow tie, and two loops that touch in a corner.
            (&[[0, 0], [9, 9], [0, 9], [9, 0]], "meets itself"),
            (&[[0, 0], [9, 9], [18, 0], [18, 18], [9, 9], [0, 18]], "meets itself"),
            (&[[0, 0], [0, 9], [900_000_001, 9]], "no place on the earth"),
        ] {
            let f = fault(r).unwrap_or_default();
            assert!(f.contains(what), "{r:?}: {f}");
        }
    }
}
