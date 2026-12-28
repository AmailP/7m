//! Level platforms: a deck a rule given to the baker puts somewhere, at sea or over the ground.

use crate::{Kind, Object};
use m7_cells::object::{read_step, read_varint, step, varint};
use m7_cells::s2cell::Cell;

/// What a platform's top is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Concrete,
    Asphalt,
}

impl Surface {
    pub const ALL: [Surface; 2] = [Surface::Concrete, Surface::Asphalt];

    pub fn name(self) -> &'static str {
        match self {
            Surface::Concrete => "concrete",
            Surface::Asphalt => "asphalt",
        }
    }

    fn code(self) -> u64 {
        match self {
            Surface::Concrete => 1,
            Surface::Asphalt => 2,
        }
    }
}

/// The part of a platform in a brick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Platform {
    /// Its corners in turn [cm], three or more, cut at the cell's sides: where it goes on, the brick
    /// beside has the rest.
    pub outline: Vec<[i32; 2]>,
    /// Its top over the sea [cm].
    pub top: i32,
    /// From its top down to its underside [cm].
    pub thick: u32,
    pub surface: Surface,
}

const PLATFORMS: &[u8; 4] = b"PLAT";

/// The object of a brick's platforms, in the order of the rules: one or more.
pub fn object(all: &[Platform], c: Cell) -> Object {
    let mut o = Object::new(Kind::Platforms, c);
    o.put(PLATFORMS, to_bytes(all));
    o
}

/// The platforms of an object.
pub fn of(o: &Object) -> Result<Vec<Platform>, String> {
    crate::of_kind(o, Kind::Platforms)?;
    if o.sections.iter().any(|s| &s.0 != PLATFORMS) {
        return Err("brick: a section that is not known here".into());
    }
    from_bytes(crate::section(o, PLATFORMS)?)
}

/// How many; of each its surface, top and thickness, how many corners, and those as steps from the one
/// before (the first from the last of the platform before).
fn to_bytes(all: &[Platform]) -> Vec<u8> {
    let mut b = Vec::new();
    varint(&mut b, all.len() as u64);
    let mut last = [0i64; 2];
    for p in all {
        varint(&mut b, p.surface.code());
        step(&mut b, p.top as i64);
        varint(&mut b, p.thick as u64);
        crate::ring_to_bytes(&mut b, &p.outline, &mut last);
    }
    b
}

fn from_bytes(b: &[u8]) -> Result<Vec<Platform>, String> {
    let mut at = 0;
    let n = read_varint(b, &mut at)?;
    let mut out = Vec::new();
    let mut last = [0i64; 2];
    for _ in 0..n {
        let code = read_varint(b, &mut at)?;
        let surface = Surface::ALL.into_iter().find(|s| s.code() == code).ok_or(format!("brick: a platform of a surface that is not known here: {code}"))?;
        let top = i32::try_from(read_step(b, &mut at)?).map_err(|_| "brick: a platform off the earth")?;
        let thick = u32::try_from(read_varint(b, &mut at)?).ok().filter(|t| *t > 0).ok_or("brick: a platform of no thickness")?;
        out.push(Platform { outline: crate::ring_from_bytes(b, &mut at, &mut last)?, top, thick, surface });
    }
    if out.is_empty() || at != b.len() {
        return Err("brick: platforms that are none, or bytes left after them".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some() -> Vec<Platform> {
        let one = |x: i32, top, surface| Platform { outline: vec![[x, 0], [x + 81_000, 0], [x + 81_000, 42_000], [x, 42_000]], top, thick: 400, surface };
        vec![one(-500, 9000, Surface::Concrete), one(7_000_000, -120, Surface::Asphalt)]
    }

    #[test]
    fn platforms_read_back() {
        let c = Cell::from_token("13173bc").unwrap();
        let o = Object::from_bytes(&object(&some(), c).to_bytes()).unwrap();
        assert_eq!((o.kind, of(&o).unwrap()), (Kind::Platforms, some()));
        // Another kind's object is none of them.
        assert!(of(&crate::Ground::default().object(c)).is_err());
        let mut o = object(&some(), c);
        o.put(b"ELSE", vec![0]);
        assert!(of(&o).unwrap_err().contains("not known"));
    }

    #[test]
    fn damaged_platforms_are_an_error() {
        let b = to_bytes(&some());
        for n in 0..b.len() {
            assert!(from_bytes(&b[..n]).is_err(), "cut to {n} bytes");
            for x in [0, 1, 0x7f, 0x80, 0xff] {
                let mut b = b.clone();
                b[n] = x;
                let _ = from_bytes(&b);
            }
        }
        assert!(from_bytes(&[b, vec![0]].concat()).is_err());
        // None, a surface of another kind, no thickness, two corners, 2^60 platforms.
        let of = |v: &[u64]| {
            let mut b = Vec::new();
            v.iter().for_each(|v| varint(&mut b, *v));
            from_bytes(&b).unwrap_err()
        };
        assert!(of(&[0]).contains("none"));
        assert!(of(&[1, 9, 0, 4, 3, 0, 0, 0, 0, 0, 0]).contains("not known here: 9"));
        assert!(of(&[1, 1, 0, 0, 3, 0, 0, 0, 0, 0, 0]).contains("no thickness"));
        assert!(of(&[1, 1, 0, 4, 2, 0, 0, 0, 0]).contains("2 corners"));
        assert!(!of(&[1 << 60]).is_empty());
    }
}
