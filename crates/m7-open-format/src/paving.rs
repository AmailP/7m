//! Paved ground: an outline a rule given to the baker says is paved, on the ground as it was measured. (Heights
//! show where ground is flat, not what it is made of: that it is paved is the rule's own statement.)

use m7_cells::object::{read_varint, varint};

/// What the ground is paved with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Asphalt,
    Setts,
}

impl Surface {
    pub const ALL: [Surface; 2] = [Surface::Asphalt, Surface::Setts];

    pub fn name(self) -> &'static str {
        match self {
            Surface::Asphalt => "asphalt",
            Surface::Setts => "setts",
        }
    }

    fn code(self) -> u64 {
        match self {
            Surface::Asphalt => 1,
            Surface::Setts => 2,
        }
    }
}

/// The widest a paved outline may be, north to south and east to west [m]. (The paving is laid out on a net of
/// half metres over the outline's box; a wider place is said in several outlines, which are one where they
/// overlap.)
pub const WIDEST: f64 = 250.0;
/// The same along a brick's own axes, which lie at any angle to north [cm]: a little over the diagonal.
const WIDEST_IN_A_BRICK: i64 = (WIDEST * 150.0) as i64;

/// The part of a paved outline in a brick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paving {
    /// Its corners in turn [cm], three or more, cut at the cell's sides: where it goes on, the brick
    /// beside has the rest.
    pub outline: Vec<[i32; 2]>,
    pub surface: Surface,
}

/// How many; of each its surface, how many corners, and those as steps from the one before (the first from
/// the last of the outline before).
pub(crate) fn to_bytes(all: &[Paving]) -> Vec<u8> {
    let mut b = Vec::new();
    varint(&mut b, all.len() as u64);
    let mut last = [0i64; 2];
    for p in all {
        varint(&mut b, p.surface.code());
        crate::ring_to_bytes(&mut b, &p.outline, &mut last);
    }
    b
}

pub(crate) fn from_bytes(b: &[u8]) -> Result<Vec<Paving>, String> {
    let mut at = 0;
    let n = read_varint(b, &mut at)?;
    let mut out = Vec::new();
    let mut last = [0i64; 2];
    for _ in 0..n {
        let code = read_varint(b, &mut at)?;
        let surface = Surface::ALL.into_iter().find(|s| s.code() == code).ok_or(format!("brick: paving of a surface that is not known here: {code}"))?;
        let outline = crate::ring_from_bytes(b, &mut at, &mut last)?;
        for d in 0..2 {
            let (lo, hi) = outline.iter().fold((i64::MAX, i64::MIN), |w, p: &[i32; 2]| (w.0.min(p[d] as i64), w.1.max(p[d] as i64)));
            if hi - lo > WIDEST_IN_A_BRICK {
                return Err(format!("brick: paving {} m wide", (hi - lo) / 100));
            }
        }
        out.push(Paving { outline, surface });
    }
    if out.is_empty() || at != b.len() {
        return Err("brick: paving that is none, or bytes left after it".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paving_that_is_not_understood_is_an_error() {
        let one = |x: i32, surface| Paving { outline: vec![[x, 0], [x + 9000, -100], [x + 30_000, 5], [x - 5000, 4000]], surface };
        let two = vec![one(0, Surface::Setts), one(700_000, Surface::Asphalt)];
        assert_eq!(from_bytes(&to_bytes(&two)).unwrap(), two);
        let wide = Paving { outline: vec![[0, 0], [i32::MAX, 5], [i32::MIN, 4000]], surface: Surface::Setts };
        assert!(from_bytes(&to_bytes(&[wide])).unwrap_err().contains("m wide"));
        // None, a surface of another kind, two corners, 2^60 outlines and corners.
        let of = |v: &[u64]| {
            let mut b = Vec::new();
            v.iter().for_each(|v| varint(&mut b, *v));
            from_bytes(&b).unwrap_err()
        };
        assert!(of(&[0]).contains("none"));
        assert!(of(&[1, 3, 3, 0, 0, 0, 0, 0, 0]).contains("not known here: 3"));
        assert!(of(&[1, 1, 2, 0, 0, 0, 0]).contains("2 corners"));
        assert!(of(&[1, 1, 1 << 60, 0, 0]).contains("corners"));
        assert!(!of(&[1 << 60]).is_empty());
    }
}
