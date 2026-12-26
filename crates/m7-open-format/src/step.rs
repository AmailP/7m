//! The steps in the ground (terrace walls), and how they are stored.

use m7_cells::object::{read_step, read_varint, step, varint};

/// A step in the ground, as a terrace wall makes: a line, with flatter ground above and below it.
/// Seen from above with x to the right and z downwards, **the higher ground is on the left** going
/// along the points: going towards +x it is on the side of -z.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Step {
    /// The line, down the middle of the fall [cm], x then z in the brick's frame. Two points or more.
    pub pts: Vec<[i32; 2]>,
    /// The ground at its foot by each point [cm].
    pub foot: Vec<i32>,
    /// The ground at its top by each point [cm].
    pub top: Vec<i32>,
}

/// The largest number that divides both.
fn common(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Column by column: how many steps, how many points each has, x, z, the foot, and the top over
/// the foot. A column starts with the largest number that divides all of it, and is stored over
/// that. A number is its step from the one before, a line's first from the first of the line before.
pub(crate) fn to_bytes(all: &[Step]) -> Vec<u8> {
    let mut b = Vec::new();
    varint(&mut b, all.len() as u64);
    for s in all {
        assert!(s.pts.len() == s.foot.len() && s.pts.len() == s.top.len(), "a step with a foot and a top by each point");
        varint(&mut b, s.pts.len() as u64);
    }
    let mut column = |of: &dyn Fn(&Step, usize) -> i64| {
        let whole = all.iter().flat_map(|s| (0..s.pts.len()).map(move |n| of(s, n).unsigned_abs())).fold(0, common).max(1);
        varint(&mut b, whole);
        let mut first = 0;
        for s in all {
            let mut last = first;
            for n in 0..s.pts.len() {
                let v = of(s, n) / whole as i64;
                step(&mut b, v - last);
                last = v;
                if n == 0 {
                    first = v;
                }
            }
        }
    };
    column(&|s, n| s.pts[n][0] as i64);
    column(&|s, n| s.pts[n][1] as i64);
    column(&|s, n| s.foot[n] as i64);
    column(&|s, n| s.top[n] as i64 - s.foot[n] as i64);
    b
}

pub(crate) fn from_bytes(b: &[u8]) -> Result<Vec<Step>, String> {
    let mut at = 0;
    let many = read_varint(b, &mut at)?;
    // (each number takes a byte or more: more of them than bytes is damage, and nothing is
    // set aside for them)
    let mut long = Vec::new();
    let mut left = b.len() as u64;
    for _ in 0..many {
        let n = read_varint(b, &mut at)?;
        left = left.checked_sub(n).ok_or("brick: more points than bytes")?;
        if n < 2 {
            return Err("brick: a step of no length".into());
        }
        long.push(n as usize);
    }
    let mut column = || -> Result<Vec<Vec<i64>>, String> {
        // (none is larger than the largest number)
        let whole = i64::try_from(read_varint(b, &mut at)?).ok().filter(|w| (1..=1 << 32).contains(w)).ok_or("brick: steps in no unit")?;
        let mut first = 0i64;
        let mut out = Vec::with_capacity(long.len());
        for &n in &long {
            let mut last = first;
            let mut line = Vec::with_capacity(n);
            for m in 0..n {
                last = last.wrapping_add(read_step(b, &mut at)?);
                if m == 0 {
                    first = last;
                }
                line.push(last.wrapping_mul(whole));
            }
            out.push(line);
        }
        Ok(out)
    };
    let (x, z, foot, over) = (column()?, column()?, column()?, column()?);
    if at != b.len() {
        return Err("brick: bytes left after its steps".into());
    }
    let whole = |v: i64| i32::try_from(v).map_err(|_| "brick: a step off the earth".to_string());
    let mut out = Vec::with_capacity(long.len());
    for l in 0..long.len() {
        let mut s = Step::default();
        for n in 0..long[l] {
            s.pts.push([whole(x[l][n])?, whole(z[l][n])?]);
            s.foot.push(whole(foot[l][n])?);
            s.top.push(whole(foot[l][n].wrapping_add(over[l][n]))?);
        }
        out.push(s);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some() -> Vec<Step> {
        let line = |x: i32, n: i32| Step { pts: (0..n).map(|m| [x + 200 * m, -x + (m * m) % 17]).collect(), foot: (0..n).map(|m| 9000 + x / 100 - m).collect(), top: (0..n).map(|m| 9150 + x / 100 + m % 5).collect() };
        vec![line(-150_000, 9), line(4, 2), line(12_000_000, 40)]
    }

    #[test]
    fn steps_read_back() {
        let ends = Step { pts: vec![[i32::MIN, i32::MAX], [i32::MAX, i32::MIN]], foot: vec![i32::MIN, i32::MAX], top: vec![i32::MAX, i32::MIN] };
        for s in [some(), Vec::new(), vec![ends]] {
            assert_eq!(from_bytes(&to_bytes(&s)).unwrap(), s);
        }
    }

    #[test]
    fn damaged_steps_are_an_error() {
        let b = to_bytes(&some());
        for n in 0..b.len() {
            assert!(from_bytes(&b[..n]).is_err(), "cut to {n} bytes");
        }
        assert!(from_bytes(&[b.clone(), vec![0]].concat()).is_err());
        // Any byte another: an error or other steps, and no more than the bytes can hold.
        for n in 0..b.len() {
            for x in [0, 1, 0x7f, 0x80, 0xff] {
                let mut b = b.clone();
                b[n] = x;
                if let Ok(s) = from_bytes(&b) {
                    assert!(s.iter().map(|s| s.pts.len()).sum::<usize>() < b.len());
                }
            }
        }
        // 2^60 steps, and one of 2^60 points.
        let (mut many, mut long) = (Vec::new(), vec![1]);
        varint(&mut many, 1 << 60);
        varint(&mut long, 1 << 60);
        assert!(from_bytes(&many).is_err() && from_bytes(&long).is_err());
        assert!(from_bytes(&[1, 1, 0, 0, 0, 0]).unwrap_err().contains("no length"));
    }
}
