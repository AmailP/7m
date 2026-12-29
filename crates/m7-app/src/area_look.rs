//! How the ground looks in an area, as the places' files of a set say it (`m7_scene::placed::Look`;
//! docs/superpowers/specs/2026-12-29-ground-look-design.md): the colours of kinds of ground, the green of slopes and
//! the bare earth of steep ground, each fading in from the area's outline. `road_view` asks it as it colours the
//! ground. What a colour decides (how much of a hillside a face is, a beach's wet band) stays the code's own colours'.

use crate::road_view::{mix, smooth01};
use m7_scene::placed::{Look, Tone};
use m7_scene::s2cell::{xyz_of_latlon, Cell};
use m7_scene::s2frame::S2Frame;
use std::sync::Arc;

type P2 = [f64; 2];
/// By the tone's number.
type Colours = [Option<[f32; 4]>; Tone::ALL.len()];

/// The earth's radius [m]: areas are ordered by their size, for which a sphere will do.
const EARTH: f64 = 6_371_000.0;

struct Area {
    /// Its file and its label, for the log.
    name: String,
    colours: Colours,
    fade: f64,
    /// Latitude and longitude [deg].
    outline: Vec<P2>,
}

/// The areas of a set that have colours, the largest first: each is laid over those before it.
#[derive(Default)]
pub(crate) struct Areas {
    all: Vec<Area>,
    stamp: u64,
}

/// What an outline goes round [m²]: worked out on the earth, so that every region has the areas in one order.
fn size(ring: &[P2]) -> f64 {
    let least = |k: usize| ring.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
    let (lat, lon) = (least(0).to_radians().sin(), least(1));
    let at = |i: usize| {
        let p = ring[i % ring.len()];
        [(p[1] - lon).to_radians(), p[0].to_radians().sin() - lat]
    };
    let twice: f64 = (0..ring.len()).map(|i| (at(i), at(i + 1))).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum();
    0.5 * twice.abs() * EARTH * EARTH
}

/// Whether a place is in an outline, and how far it is from it [m].
fn stands(outline: &[P2], p: P2) -> (bool, f64) {
    let (mut inside, mut least) = (false, f64::INFINITY);
    let mut a = outline[outline.len() - 1];
    for &b in outline {
        let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
        if (a[1] > p[1]) != (b[1] > p[1]) && q[0] < d[0] * q[1] / d[1] {
            inside = !inside;
        }
        let t = ((q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
        let off = [q[0] - t * d[0], q[1] - t * d[1]];
        least = least.min(off[0] * off[0] + off[1] * off[1]);
        a = b;
    }
    (inside, least.sqrt())
}

/// How much of an area's colours a place has: none outside its outline and on it, all of them `fade` [m] inside.
fn weight(outline: &[P2], fade: f64, p: P2) -> f32 {
    match stands(outline, p) {
        (false, _) => 0.0,
        (true, d) if d >= fade => 1.0,
        (true, d) => smooth01((d / fade) as f32),
    }
}

impl Area {
    /// Whether it may lie in level-5 cell `home` or in one beside it: a corner of it does, or it holds the middle of one.
    fn near(&self, home: Cell) -> bool {
        let cells: Vec<Cell> = home.neighbours().into_iter().flatten().chain([home]).collect();
        if self.outline.iter().any(|p| cells.contains(&Cell::of_latlon(p[0], p[1], home.level))) {
            return true;
        }
        let frame = m7_open_format::frame_of(home);
        let ring = local(&self.outline, &frame);
        cells.iter().any(|c| {
            let k = frame.corners(*c);
            stands(&ring, [0, 1].map(|a| k.iter().map(|p| p[a]).sum::<f64>() / 4.0)).0
        })
    }
}

fn local(outline: &[P2], frame: &S2Frame) -> Vec<P2> {
    outline.iter().map(|p| frame.local_of(xyz_of_latlon(p[0], p[1]))).collect()
}

impl Areas {
    /// Those of these files that have colours, each with its file's name. Of two of one size the later file's lies over the
    /// other, and in one file the later entry's.
    pub fn of<'a>(files: impl IntoIterator<Item = (&'a str, &'a [Look])>) -> Areas {
        let mut all: Vec<((i64, &str, usize), Area)> = Vec::new();
        for (file, looks) in files {
            for (n, l) in looks.iter().enumerate().filter(|l| !l.1.colours.is_empty()) {
                let colours = Tone::ALL.map(|t| l.colours.get(&t).map(|c| [c[0], c[1], c[2], 255].map(|v| v as f32 / 255.0)));
                // (to a square metre: the same outline from another corner is as large)
                let order = (-size(&l.outline).round() as i64, file, n);
                all.push((order, Area { name: format!("{file}: {}", l.label), colours, fade: l.fade_m, outline: l.outline.clone() }));
            }
        }
        all.sort_by(|a, b| a.0.cmp(&b.0));
        let all: Vec<Area> = all.into_iter().map(|a| a.1).collect();
        let words: String = all.iter().map(|a| format!("{:?} {:?} {:?} {:?}\n", a.name, a.colours, a.fade, a.outline)).collect();
        let stamp = if all.is_empty() { 0 } else { m7_scene::overrides::checksum(words.as_bytes()).max(1) };
        Areas { all, stamp }
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// Tells one look from another; 0 where there is none.
    pub fn stamp(&self) -> u64 {
        self.stamp
    }

    /// The names of those that lie in none of these level-5 cells, nor beside one.
    pub fn outside(&self, cells: &[Cell]) -> Vec<String> {
        self.all.iter().filter(|a| !cells.iter().any(|c| a.near(*c))).map(|a| a.name.clone()).collect()
    }
}

/// An area in a region's metres.
struct Here {
    colours: Colours,
    fade: f64,
    outline: Vec<P2>,
    /// [x0, x1, z0, z1]
    bounds: [f64; 4],
}

/// The areas of a set that concern one region, in its frame, the largest first.
#[derive(Default)]
pub(crate) struct AreaLook {
    all: Vec<Here>,
    stamp: u64,
    /// How many outlines were walked, of this look alone: the tests run side by side.
    #[cfg(test)]
    walked: std::sync::atomic::AtomicUsize,
}

impl AreaLook {
    /// The look of the region of level-5 cell `home`, whose frame is `frame`.
    pub fn of(areas: &Areas, frame: &S2Frame, home: Cell) -> AreaLook {
        let here = |a: &Area| {
            let outline = local(&a.outline, frame);
            let bounds = outline.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])]);
            Here { colours: a.colours, fade: a.fade, outline, bounds }
        };
        AreaLook { all: areas.all.iter().filter(|a| a.near(home)).map(here).collect(), stamp: areas.stamp, ..Default::default() }
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// That of the areas it is of.
    pub fn stamp(&self) -> u64 {
        self.stamp
    }

    /// The areas that hold the place (x, z) of the frame, and how much of each.
    pub fn at(self: &Arc<Self>, p: P2) -> Tint {
        let mut of = Vec::new();
        for (n, a) in self.all.iter().enumerate() {
            let b = a.bounds;
            if p[0] < b[0] || p[0] > b[1] || p[1] < b[2] || p[1] > b[3] {
                continue;
            }
            #[cfg(test)]
            self.walked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let w = weight(&a.outline, a.fade, p);
            if w > 0.0 {
                of.push((n, w));
            }
        }
        if of.is_empty() { Tint::NONE } else { Tint { look: Some(self.clone()), of } }
    }

    #[cfg(test)]
    pub fn walked(&self) -> usize {
        self.walked.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// What the areas at one place do to its colours.
pub(crate) struct Tint {
    look: Option<Arc<AreaLook>>,
    /// The numbers of the areas that hold the place, the largest first, and how much of each it has.
    of: Vec<(usize, f32)>,
}

impl Tint {
    /// Where no area is.
    pub const NONE: Tint = Tint { look: None, of: Vec::new() };

    pub fn is_none(&self) -> bool {
        self.of.is_empty()
    }

    /// The colour of `tone` there, where the code's own is `code`: the same bits where no area gives it one.
    pub fn colour(&self, tone: Tone, code: [f32; 4]) -> [f32; 4] {
        let Some(look) = &self.look else { return code };
        let mine = self.of.iter().filter_map(|(n, w)| Some((look.all[*n].colours[tone as usize]?, *w)));
        mine.fold(code, |c, (own, w)| mix(c, own, w))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::landmarks::tests::latlon;
    use crate::made::{cell, middle};
    use crate::road_view::mix;
    use m7_open_format::frame_of;
    use m7_scene::placed;

    const CODE: [f32; 4] = [0.50, 0.49, 0.46, 1.0];

    /// An entry's text: its colours, its fade and its corners, latitude and longitude [deg].
    pub(crate) fn entry(label: &str, colours: &str, fade_m: f64, ring: &[P2]) -> String {
        let ring: Vec<String> = ring.iter().map(|p| format!("({:.9}, {:.9})", p[0], p[1])).collect();
        format!("(label: {label:?}, colours: {{ {colours} }}, fade_m: {fade_m:?}, outline: [{}])", ring.join(", "))
    }

    pub(crate) fn text(entries: &[String]) -> String {
        format!("(drawn_from: \"a test\", look: [{}])", entries.join(", "))
    }

    /// The corners of a square `half` [m] to each side of a place `d` [m] (x, z) from the made-up brick's middle.
    pub(crate) fn square(d: P2, half: f64) -> Vec<P2> {
        [[-half, -half], [half, -half], [half, half], [-half, half]].map(|c| latlon([d[0] + c[0], d[1] + c[1]])).to_vec()
    }

    fn areas(files: &[(&str, String)]) -> Areas {
        let read: Vec<(&str, placed::File)> = files.iter().map(|(n, t)| (*n, placed::of(t).unwrap())).collect();
        Areas::of(read.iter().map(|(n, f)| (*n, &f.look[..])))
    }

    /// The look of the made-up brick's region with these files.
    pub(crate) fn here(files: &[(&str, String)]) -> Arc<AreaLook> {
        Arc::new(AreaLook::of(&areas(files), &frame_of(cell()), cell().parent(m7_scene::geo::FRAME_LEVEL)))
    }

    /// The look of one area, `half` metres to each side of the middle, and a place `d` metres inside its west side.
    fn one(colours: &str, fade_m: f64, half: f64) -> (Arc<AreaLook>, impl Fn(f64) -> P2) {
        let look = here(&[("a.ron", text(&[entry("one", colours, fade_m, &square([0.0; 2], half))]))]);
        let m = middle(cell());
        (look, move |d| [m[0] - half + d, m[1]])
    }

    fn close(a: [f32; 4], b: [f32; 4], by: f32) {
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() <= by), "{a:?} for {b:?}");
    }

    #[test]
    fn the_colour_fades_in_from_the_outline() {
        let (look, at) = one("\"rock\": \"B9B4A8\"", 40.0, 100.0);
        let want = [0xB9 as f32 / 255.0, 0xB4 as f32 / 255.0, 0xA8 as f32 / 255.0, 1.0];
        let rock = |d: f64| look.at(at(d)).colour(Tone::Rock, CODE);
        assert_eq!(rock(-5.0), CODE);
        close(rock(0.0), CODE, 1e-6);
        // (the shading's own step: a sixth of the way at a quarter of the fade, half at half)
        close(rock(10.0), mix(CODE, want, 0.15625), 1e-5);
        close(rock(20.0), mix(CODE, want, 0.5), 1e-5);
        close(rock(40.0), want, 1e-5);
        close(rock(100.0), want, 1e-6);
        assert_eq!(look.at(at(100.0)).colour(Tone::Grass, CODE), CODE, "a kind it does not name");
    }

    #[test]
    fn without_a_fade_the_colour_is_whole_inside() {
        let (look, at) = one("\"hill\": \"FF0000\"", 0.0, 100.0);
        close(look.at(at(0.01)).colour(Tone::Hill, CODE), [1.0, 0.0, 0.0, 1.0], 1e-6);
        assert_eq!(look.at(at(-0.01)).colour(Tone::Hill, CODE), CODE);
    }

    #[test]
    fn the_smaller_has_the_word() {
        let of = |label: &str, rgb: &str, half: f64| entry(label, &format!("\"rock\": {rgb:?}"), 0.0, &square([0.0; 2], half));
        let (large, small) = (of("large", "000000", 100.0), of("small", "FFFFFF", 25.0));
        let m = middle(cell());
        let rock = |l: &Arc<AreaLook>, x: f64| l.at([m[0] + x, m[1]]).colour(Tone::Rock, CODE);
        for files in [
            vec![("a.ron", text(&[large.clone(), small.clone()]))],
            vec![("a.ron", text(&[small.clone(), large.clone()]))],
            vec![("a.ron", text(&[small.clone()])), ("b.ron", text(&[large.clone()]))],
            vec![("b.ron", text(&[large.clone()])), ("a.ron", text(&[small.clone()]))],
        ] {
            let look = here(&files);
            close(rock(&look, 0.0), [1.0; 4], 1e-6);
            close(rock(&look, 60.0), [0.0, 0.0, 0.0, 1.0], 1e-6);
        }
        // Of one size: the later file's lies over the other, and in a file the later entry's, whichever is given first
        // and at whichever corner an outline begins.
        let mut turned = square([0.0; 2], 25.0);
        turned.rotate_left(1);
        let (black, white) = (entry("black", "\"rock\": \"000000\"", 0.0, &turned), of("white", "FFFFFF", 25.0));
        for files in [
            vec![("a.ron", text(&[black.clone()])), ("b.ron", text(&[white.clone()]))],
            vec![("b.ron", text(&[white.clone()])), ("a.ron", text(&[black.clone()]))],
            vec![("a.ron", text(&[black.clone(), white.clone()]))],
        ] {
            close(rock(&here(&files), 0.0), [1.0; 4], 1e-6);
        }
    }

    /// Two fades over each other: the smaller is mixed into what the larger gave.
    #[test]
    fn a_fading_area_lies_over_what_is_under_it() {
        let of = |rgb: &str, half: f64| entry("one", &format!("\"rock\": {rgb:?}"), 40.0, &square([0.0; 2], half));
        let look = here(&[("a.ron", text(&[of("FFFFFF", 80.0), of("000000", 100.0)]))]);
        let m = middle(cell());
        // (20 m inside the small one, 40 m inside the large)
        close(look.at([m[0] - 60.0, m[1]]).colour(Tone::Rock, CODE), [0.5, 0.5, 0.5, 1.0], 1e-5);
    }

    /// A place on the line between two regions has one colour whichever of them it is drawn in: to half a step of a
    /// stored colour, as the two frames stretch distances a little differently.
    #[test]
    fn one_colour_from_either_side() {
        let a = cell().parent(m7_scene::geo::FRAME_LEVEL);
        let shared = |b: &Cell| a.corners_xyz().into_iter().filter(|p| b.corners_xyz().iter().any(|q| (0..3).all(|k| (p[k] - q[k]).abs() < 1e-9))).collect::<Vec<_>>();
        let b = a.neighbours().into_iter().flatten().find(|b| shared(b).len() == 2).expect("a cell that shares a side");
        let [p, q] = shared(&b)[..] else { unreachable!() };
        let (fa, fb) = (frame_of(a), frame_of(b));
        let (p, q) = (fa.local_of(p), fa.local_of(q));
        let long = (q[0] - p[0]).hypot(q[1] - p[1]);
        let along = [(q[0] - p[0]) / long, (q[1] - p[1]) / long];
        let m = [0.5 * (p[0] + q[0]), 0.5 * (p[1] + q[1])];
        let earth = |x: f64, z: f64| m7_scene::s2cell::latlon_of_xyz(fa.xyz(m[0] + x, m[1] + z));
        let ring = [earth(-100.0, -100.0), earth(100.0, -100.0), earth(100.0, 100.0), earth(-100.0, 100.0)];
        let all = areas(&[("a.ron", text(&[entry("on the line", "\"rock\": \"FFFFFF\"", 40.0, &ring)]))]);
        let looks = [(fa, a), (fb, b)].map(|(f, c)| (f, Arc::new(AreaLook::of(&all, &f, c))));
        let mut fading = 0;
        for i in -15..=15 {
            for off in [-10.0, 0.0, 10.0] {
                let (u, v) = (10.0 * i as f64, off);
                let on = m7_scene::s2cell::latlon_of_xyz(fa.xyz(m[0] + u * along[0] - v * along[1], m[1] + u * along[1] + v * along[0]));
                let [one, other] = [0, 1].map(|k| looks[k].1.at(looks[k].0.local_of(xyz_of_latlon(on[0], on[1]))).colour(Tone::Rock, [0.0, 0.0, 0.0, 1.0]));
                close(one, other, 1.0 / 510.0);
                fading += (one[0] > 0.01 && one[0] < 0.99) as usize;
            }
        }
        assert!(fading > 5, "{fading} places in the fade");
    }

    #[test]
    fn outside_every_box_nothing_is_asked() {
        let ring: Vec<P2> = (0..4096).map(|i| (i as f64 / 4096.0 * std::f64::consts::TAU).sin_cos()).map(|(s, c)| latlon([500.0 * c, 500.0 * s])).collect();
        let look = here(&[("a.ron", text(&[entry("round", "\"rock\": \"FF0000\", \"hill\": \"00FF00\"", 40.0, &ring)]))]);
        let m = middle(cell());
        let far = look.at([m[0] + 1500.0, m[1]]);
        assert_eq!((look.walked(), far.colour(Tone::Rock, CODE)), (0, CODE));
        // In its box and out of it; and inside, where every colour comes of one walk.
        assert_eq!(look.at([m[0] + 450.0, m[1] + 450.0]).colour(Tone::Rock, CODE), CODE);
        assert_eq!(look.walked(), 1);
        let t = look.at([m[0], m[1]]);
        close(t.colour(Tone::Rock, CODE), [1.0, 0.0, 0.0, 1.0], 1e-6);
        close(t.colour(Tone::Hill, CODE), [0.0, 1.0, 0.0, 1.0], 1e-6);
        assert_eq!(look.walked(), 2);
        assert_eq!(Tint::NONE.colour(Tone::Rock, CODE), CODE);
    }

    #[test]
    fn an_area_far_from_the_region_is_left_out_and_named() {
        let home = cell().parent(m7_scene::geo::FRAME_LEVEL);
        let ring = |lat: f64, lon: f64, half: P2| [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]].map(|s| [lat + s[0] * half[0], lon + s[1] * half[1]]);
        let p = latlon([0.0; 2]);
        let red = "\"rock\": \"FF0000\"";
        // (six degrees of latitude: some 670 km)
        let far = text(&[entry("the hills", red, 0.0, &ring(p[0] - 6.0, p[1], [0.1, 0.1]))]);
        let near = text(&[entry("a yard", red, 0.0, &ring(p[0], p[1], [0.01, 0.01]))]);
        let all = areas(&[("far.ron", far.clone()), ("near.ron", near)]);
        assert_eq!(all.outside(&[home]), ["far.ron: the hills"]);
        let hills = Cell::of_latlon(p[0] - 6.0, p[1], home.level);
        assert_eq!((all.outside(&[home, hills]), all.outside(&[]).len()), (Vec::new(), 2));
        let look = here(&[("far.ron", far)]);
        let there = frame_of(cell()).local_of(xyz_of_latlon(p[0] - 6.0, p[1]));
        assert_eq!((look.at(there).colour(Tone::Rock, CODE), look.is_empty()), (CODE, true));
        // A country: no corner of it is in the cells round here, and it lies over all of them.
        let country = [("country.ron", text(&[entry("all of it", red, 0.0, &ring(p[0], p[1], [8.0, 14.0]))]))];
        assert!(areas(&country).outside(&[home]).is_empty());
        close(here(&country).at(middle(cell())).colour(Tone::Rock, CODE), [1.0, 0.0, 0.0, 1.0], 1e-6);
    }

    #[test]
    fn equal_looks_have_one_stamp() {
        let of = |rgb: &str, fade: f64, half: f64| areas(&[("a.ron", text(&[entry("one", &format!("\"rock\": {rgb:?}"), fade, &square([0.0; 2], half))]))]).stamp();
        let one = of("B9B4A8", 40.0, 100.0);
        assert_eq!(one, of("B9B4A8", 40.0, 100.0));
        for other in [of("B9B4A9", 40.0, 100.0), of("B9B4A8", 41.0, 100.0), of("B9B4A8", 40.0, 100.5)] {
            assert_ne!(one, other);
        }
        // None: no look, and one that gives a kind of ground alone.
        let yard = "(drawn_from: \"a test\", look: [(label: \"a yard\", ground: Rock, outline: [(45.0, 10.0), (45.0, 10.1), (45.1, 10.1)])])";
        for none in [areas(&[]), areas(&[("a.ron", yard.to_string())])] {
            assert!(none.is_empty() && none.stamp() == 0);
        }
        assert!(one != 0 && here(&[]).is_empty());
    }
}
