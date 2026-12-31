//! What the places' files of a set say of the kind of ground in one region (`overrides::Places`), in the region's own
//! metres: the areas the join lays over the map's land. They are in the text files that are there once a set is opened, so
//! no brick waits for them.

use crate::area_look::{local, near, size};
use crate::landmarks::bounds;
use crate::overrides::Places;
use m7_osm_format::{grows, land, surface};
use m7_scene::join::{self, KindArea};
use m7_scene::placed::{Ground, Paving};
use m7_scene::s2cell::Cell;
use m7_scene::s2frame::S2Frame;
use m7_scene::world::grow;
use std::sync::OnceLock;

pub(crate) struct Region {
    frame: S2Frame,
    /// Largest first.
    all: Vec<One>,
}

struct One {
    name: String,
    kind: KindArea,
    /// Its box [x0, x1, z0, z1].
    over: [f64; 4],
    /// Whether it is paving on open water, once a brick near it has been joined.
    wet: OnceLock<bool>,
}

/// The map's words for a kind of ground: what it is, what it is paved with, what grows there.
fn of_map(g: Ground) -> (u8, Option<i32>, Option<i32>) {
    let plain = |kind| (kind, None, None);
    let paved = |with| (land::SQUARE, Some(with), None);
    match g {
        Ground::Sand => plain(land::SAND),
        Ground::Grass => plain(land::GRASS),
        Ground::Scrub => plain(land::SCRUB),
        Ground::Trees => plain(land::TREES),
        Ground::Rock => plain(land::ROCK),
        Ground::Orchard => plain(land::ORCHARD),
        Ground::Vineyard => (land::ORCHARD, None, Some(grows::VINES)),
        Ground::Wetland => plain(land::WETLAND),
        Ground::Gravel => plain(land::GRAVEL),
        Ground::Paved(Paving::Asphalt) => paved(surface::ASPHALT),
        Ground::Paved(Paving::Stone) => paved(surface::SETT),
        // (a file that says so is not taken in: `placed`)
        Ground::Paved(Paving::Gravel) => paved(surface::GRAVEL),
    }
}

impl Region {
    /// What `places` say of the region of level-5 cell `home`, in its frame, and of what lies beside it.
    pub fn of(home: Cell, frame: S2Frame, places: &Places) -> Region {
        let mut all: Vec<((i64, &str, usize), One)> = Vec::new();
        for (file, (_, f)) in &places.files {
            for (n, l) in f.look.iter().enumerate() {
                let Some(ground) = l.ground.filter(|_| near(&l.outline, home)) else { continue };
                let (kind, surface, grows) = of_map(ground);
                let name = format!("{file}: {}", l.label);
                let outline = local(&l.outline, &frame);
                if surface.is_some() && join::too_wide(&outline) {
                    bevy::log::info!("{name}: too wide for a square that streets run into: it is paved ground");
                }
                let over = bounds(&outline);
                // (the order of the ground's colours by area: `area_look`)
                all.push(((-size(&l.outline).round() as i64, file, n), One { name, kind: KindArea { kind, surface, grows, outline }, over, wet: OnceLock::new() }));
            }
        }
        all.sort_by(|a, b| a.0.cmp(&b.0));
        Region { frame, all: all.into_iter().map(|a| a.1).collect() }
    }

    /// The areas that come within `by` metres of cell `c`, the largest first. `wet`: whether an outline holds open water;
    /// asked once of each paved one near enough, which is left out if it does.
    pub fn kinds(&self, c: Cell, by: f64, wet: &dyn Fn(&[[f64; 2]]) -> Result<bool, String>) -> Result<Vec<KindArea>, String> {
        let b = grow(self.frame.bbox(c), by);
        let mut out = Vec::new();
        for a in self.all.iter().filter(|a| a.over[0] <= b[1] && a.over[1] >= b[0] && a.over[2] <= b[3] && a.over[3] >= b[2]) {
            if a.kind.surface.is_some() && a.wet.get().is_none() {
                let on_water = wet(&a.kind.outline)?;
                if a.wet.set(on_water).is_ok() && on_water {
                    bevy::log::warn!("{}: paving on open water: left out", a.name);
                }
            }
            if a.wet.get() != Some(&true) {
                out.push(a.kind.clone());
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::landmarks::tests::latlon;
    use crate::made::{cell, middle};
    use crate::overrides::tests::places;
    use m7_scene::overrides::Part;
    use std::cell::RefCell;

    type P2 = [f64; 2];

    /// A box as an outline, its corners [m] east and south of the made-up brick's middle.
    pub(crate) fn boxed(a: P2, b: P2) -> String {
        let corner = |x: f64, z: f64| latlon([x, z]).map(|v| format!("{v:.9}")).join(", ");
        format!("[({}), ({}), ({}), ({})]", corner(a[0], a[1]), corner(b[0], a[1]), corner(b[0], b[1]), corner(a[0], b[1]))
    }

    /// A places' file with these areas: their labels, what they say, their outlines.
    pub(crate) fn file(areas: &[(&str, &str, String)]) -> String {
        let one = |(label, says, outline): &(&str, &str, String)| format!("(label: \"{label}\", {says}, outline: {outline})");
        format!("(drawn_from: \"a test\", look: [{}])", areas.iter().map(one).collect::<Vec<_>>().join(", "))
    }

    fn region(files: &[(&'static str, String)]) -> Region {
        let (p, faults, _) = places(files.iter().map(|(name, text)| (Part::Ours, *name, Some(text.clone().into_bytes()))).collect());
        assert!(faults.is_empty(), "{faults:?}");
        Region::of(cell().parent(5), m7_open_format::frame_of(cell()), &p)
    }

    fn dry(_: &[P2]) -> Result<bool, String> {
        Ok(false)
    }

    /// The areas with a kind of ground come largest first, of two as large the later file's last, in the region's metres;
    /// those with colours alone do not come at all.
    #[test]
    fn the_areas_with_a_kind_come_the_smallest_last() {
        let as_large = |says: &'static str| ("as large", says, boxed([-10.0, -10.0], [10.0, 10.0]));
        let a = file(&[as_large("ground: Paved(Stone)"), ("large", "ground: Rock", boxed([-400.0, -300.0], [400.0, 300.0])), ("a colour", "colours: { \"rock\": \"B9B4A8\" }", boxed([-20.0, -20.0], [20.0, 20.0]))]);
        let r = region(&[("b.ron", file(&[as_large("ground: Paved(Asphalt)")])), ("a.ron", a)]);
        let all = r.kinds(cell(), 0.0, &dry).unwrap();
        assert_eq!(all.iter().map(|a| (a.kind, a.surface)).collect::<Vec<_>>(), [(land::ROCK, None), (land::SQUARE, Some(surface::SETT)), (land::SQUARE, Some(surface::ASPHALT))]);
        let m = middle(cell());
        let near = |p: P2, x: f64, z: f64| (p[0] - m[0] - x).hypot(p[1] - m[1] - z) < 0.01;
        assert!(near(all[0].outline[0], -400.0, -300.0) && near(all[0].outline[2], 400.0, 300.0), "{:?}", all[0].outline);
    }

    /// A vineyard is an orchard of the map's words where vines grow.
    #[test]
    fn a_file_can_say_vineyard() {
        let r = region(&[("vines.ron", file(&[("vines", "ground: Vineyard", boxed([-20.0, -20.0], [20.0, 20.0])), ("trees", "ground: Orchard", boxed([-10.0, -10.0], [10.0, 10.0]))]))]);
        let all = r.kinds(cell(), 0.0, &dry).unwrap();
        assert_eq!(all.iter().map(|a| (a.kind, a.grows)).collect::<Vec<_>>(), [(land::ORCHARD, Some(grows::VINES)), (land::ORCHARD, None)]);
    }

    /// A brick is given what comes near it, and no other.
    #[test]
    fn a_brick_has_the_areas_that_reach_it() {
        let r = region(&[("yard.ron", file(&[("a yard", "ground: Grass", boxed([-10.0, -10.0], [10.0, 10.0]))]))]);
        let far = cell().neighbours()[0].unwrap();
        assert_eq!([r.kinds(cell(), 0.0, &dry), r.kinds(far, 0.0, &dry), r.kinds(far, 5000.0, &dry)].map(|k| k.unwrap().len()), [1, 0, 1]);
    }

    /// Paving on open water is left out, for every brick, and asked of once; a kind that is no paving may lie there.
    #[test]
    fn no_paving_lies_on_open_water() {
        let r = region(&[("shore.ron", file(&[("a quay", "ground: Paved(Asphalt)", boxed([-10.0, -10.0], [10.0, 10.0])), ("a marsh", "ground: Wetland", boxed([-90.0, -90.0], [90.0, 90.0]))]))]);
        let asked = RefCell::new(0);
        let wet = |_: &[P2]| {
            *asked.borrow_mut() += 1;
            Ok(true)
        };
        // (a map that does not answer is asked for again)
        assert!(r.kinds(cell(), 0.0, &|_| Err("no answer".into())).is_err());
        for _ in 0..2 {
            assert_eq!(r.kinds(cell(), 0.0, &wet).unwrap().iter().map(|a| a.kind).collect::<Vec<_>>(), [land::WETLAND]);
        }
        assert_eq!(*asked.borrow(), 1);
    }
}
