//! How the ground looks in an area, as the places' files of a set say it (`m7_scene::placed::Look`;
//! docs/superpowers/specs/2026-12-29-ground-look-design.md): the colours of kinds of ground, the green of slopes and
//! the bare earth of steep ground, each fading in from the area's outline, and the beds its steep rock is drawn in
//! (docs/superpowers/specs/2026-12-31-rock-faces-design.md). `road_view` asks it as it draws the ground. What a colour decides (how much of a hillside a face is, a beach's wet band) stays the code's own colours'.

use crate::blend::{mix, smooth01};
use m7_scene::placed::{Look, Rock, Tone};
use m7_scene::s2cell::{latlon_of_xyz, xyz_of_latlon, Cell};
use m7_scene::s2frame::S2Frame;
use std::sync::atomic::{AtomicBool, Ordering};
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
    rock: Option<Rock>,
    fade: f64,
    /// Latitude and longitude [deg].
    outline: Vec<P2>,
}

/// Whether an entry says how the ground is drawn, beside or in the place of what kind it is.
pub(crate) fn drawn(l: &Look) -> bool {
    !l.colours.is_empty() || l.rock.is_some()
}

/// The areas of a set that have colours or beds, the largest first: each is laid over those before it.
#[derive(Default)]
pub(crate) struct Areas {
    all: Vec<Area>,
    stamp: u64,
}

/// What an outline goes round [m²]: worked out on the earth, so that every region has the areas in one order.
pub(crate) fn size(ring: &[P2]) -> f64 {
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
    for (a, b) in sides(outline) {
        inside ^= passes(a, b, p, 0);
        least = least.min(off(a, b, p));
    }
    (inside, least.sqrt())
}

/// How much of an area's colours a place has that `stands` so: none outside its outline and on it, all of them `fade` [m]
/// inside.
fn share((inside, d): (bool, f64), fade: f64) -> f32 {
    match inside {
        false => 0.0,
        true if d >= fade => 1.0,
        true => smooth01((d / fade) as f32),
    }
}

/// How far `p` is from the side a to b, squared [m²].
fn off(a: P2, b: P2, p: P2) -> f64 {
    let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let t = ((q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
    let off = [q[0] - t * d[0], q[1] - t * d[1]];
    off[0] * off[0] + off[1] * off[1]
}

/// Whether the side a to b passes `p` on the side of the greater coordinate `k`, on the line through `p` along it.
fn passes(a: P2, b: P2, p: P2, k: usize) -> bool {
    let o = 1 - k;
    (a[o] > p[o]) != (b[o] > p[o]) && p[k] - a[k] < (b[k] - a[k]) * (p[o] - a[o]) / (b[o] - a[o])
}

/// The most squares along a side of the grid over an area, and the least side of one [m]. (Our choices. The ceiling keeps
/// what an area costs to prepare and to keep within bounds however large it is (docs/design.md has the figures). Smaller squares than the
/// second would save nothing: with the fade most areas have, all of them by the outline are asked for their sides.)
const SQUARES: usize = 256;
const LEAST: f64 = 40.0;

/// Squares over an area's box, so that a place is held against the few sides near it and most places against none: in a
/// square that no side comes near, all is outside, or all inside and past the fade. The others list the sides that a
/// place in them can be nearest to, or have between itself and the square's middle.
struct Grid {
    /// The box's corner, a square's side [m], and how many squares there are along the grid's.
    from: P2,
    side: f64,
    n: usize,
    /// Whether the middle of a square is inside the outline.
    inside: Vec<bool>,
    /// By the square, where its sides begin in `sides`, and how many they are.
    lists: Vec<[u32; 2]>,
    /// Numbers of corners: a side runs from its corner to the next.
    sides: Vec<u16>,
}

impl Grid {
    fn of(outline: &[P2], fade: f64, b: [f64; 4]) -> Grid {
        let long = (b[1] - b[0]).max(b[3] - b[2]);
        let n = ((long / LEAST).ceil().max(1.0) as usize).next_power_of_two().min(SQUARES);
        let mut g = Grid { from: [b[0], b[2]], side: long / n as f64, n, inside: vec![false; n * n], lists: vec![[0; 2]; n * n], sides: Vec::new() };
        // Row by row, where the sides cross the line through the squares' middles.
        for k in 0..n {
            let z = g.middle([0, k], 1)[1];
            let mut at: Vec<f64> = sides(outline).filter(|(a, b)| (a[1] > z) != (b[1] > z)).map(|(a, b)| a[0] + (b[0] - a[0]) * (z - a[1]) / (b[1] - a[1])).collect();
            at.sort_by(f64::total_cmp);
            for i in 0..n {
                let x = g.middle([i, k], 1)[0];
                g.inside[k * n + i] = (at.len() - at.partition_point(|c| *c <= x)) % 2 == 1;
            }
        }
        g.list(outline, fade, [0, 0], n, &(0..outline.len() as u16).collect::<Vec<_>>());
        g
    }

    /// The middle of the block of `n` by `n` squares that begins at square `at`.
    fn middle(&self, at: [usize; 2], n: usize) -> P2 {
        [0, 1].map(|k| self.from[k] + (at[k] as f64 + 0.5 * n as f64) * self.side)
    }

    /// Lists the sides of a block of squares, of those that its larger block has.
    fn list(&mut self, outline: &[P2], fade: f64, at: [usize; 2], n: usize, of: &[u16]) {
        let c = self.middle(at, n);
        // (from the middle to a corner, and a millimetre for the last bits)
        let reach = 0.5 * n as f64 * self.side * std::f64::consts::SQRT_2 + 1e-3;
        let next = |i: u16| outline[(i as usize + 1) % outline.len()];
        let far: Vec<f64> = of.iter().map(|i| off(outline[*i as usize], next(*i), c).sqrt()).collect();
        // The nearest side of a place in the block is at most twice the reach further from the middle than the middle's
        // own; past the fade no side counts, and one that crosses the block is within its reach.
        let most = (far.iter().copied().fold(f64::INFINITY, f64::min) + 2.0 * reach).min(fade + reach);
        let near: Vec<u16> = of.iter().zip(&far).filter(|(_, d)| **d <= most).map(|(i, _)| *i).collect();
        if near.is_empty() {
            return;
        }
        if n == 1 {
            self.lists[at[1] * self.n + at[0]] = [self.sides.len() as u32, near.len() as u32];
            self.sides.extend(near);
            return;
        }
        let h = n / 2;
        for [i, k] in [[0, 0], [h, 0], [0, h], [h, h]] {
            self.list(outline, fade, [at[0] + i, at[1] + k], h, &near);
        }
    }

    /// The square of a place; None out of the grid.
    fn square(&self, p: P2) -> Option<usize> {
        let [i, k] = [0, 1].map(|k| (p[k] - self.from[k]) / self.side);
        // (the far sides of the box belong to the last squares)
        let on = |v: f64| (0.0..=self.n as f64).contains(&v).then(|| (v as usize).min(self.n - 1));
        Some(on(k)? * self.n + on(i)?)
    }

    fn near(&self, square: usize) -> &[u16] {
        let [from, n] = self.lists[square].map(|v| v as usize);
        &self.sides[from..from + n]
    }

    /// How a place of `square` stands (`stands`), its distance to the outline where that is less than the fade.
    fn stands(&self, outline: &[P2], square: usize, p: P2) -> (bool, f64) {
        let c = self.middle([square % self.n, square / self.n], 1);
        let (mut inside, mut least) = (self.inside[square], f64::INFINITY);
        for i in self.near(square) {
            let (a, b) = (outline[*i as usize], outline[(*i as usize + 1) % outline.len()]);
            // (from the place to under the middle, and from there to the middle: each side crossed turns it round)
            inside ^= passes(a, b, p, 0) != passes(a, b, [c[0], p[1]], 0);
            inside ^= passes(a, b, [c[0], p[1]], 1) != passes(a, b, c, 1);
            least = least.min(off(a, b, p));
        }
        (inside, least.sqrt())
    }
}

/// An outline's sides, each from its corner to the next.
fn sides(outline: &[P2]) -> impl Iterator<Item = (P2, P2)> + '_ {
    outline.iter().copied().zip(outline.iter().copied().cycle().skip(1))
}

/// Whether an outline may lie in level-5 cell `home` or in one beside it: a corner of it does, or it holds the middle of one.
pub(crate) fn near(outline: &[P2], home: Cell) -> bool {
    let cells: Vec<Cell> = home.neighbours().into_iter().flatten().chain([home]).collect();
    if outline.iter().any(|p| cells.contains(&Cell::of_latlon(p[0], p[1], home.level))) {
        return true;
    }
    let frame = m7_open_format::frame_of(home);
    let ring = local(outline, &frame);
    cells.iter().any(|c| {
        let k = frame.corners(*c);
        stands(&ring, [0, 1].map(|a| k.iter().map(|p| p[a]).sum::<f64>() / 4.0)).0
    })
}

pub(crate) fn local(outline: &[P2], frame: &S2Frame) -> Vec<P2> {
    outline.iter().map(|p| frame.local_of(xyz_of_latlon(p[0], p[1]))).collect()
}

impl Areas {
    /// Those of these files that have colours or beds (`drawn`), each with its file's name. Of two of one size the later file's lies over the
    /// other, and in one file the later entry's.
    pub fn of<'a>(files: impl IntoIterator<Item = (&'a str, &'a [Look])>) -> Areas {
        let mut all: Vec<((i64, &str, usize), Area)> = Vec::new();
        for (file, looks) in files {
            for (n, l) in looks.iter().enumerate().filter(|l| drawn(l.1)) {
                let colours = Tone::ALL.map(|t| l.colours.get(&t).map(|c| [c[0], c[1], c[2], 255].map(|v| v as f32 / 255.0)));
                // (to a square metre: the same outline from another corner is as large)
                let order = (-size(&l.outline).round() as i64, file, n);
                all.push((order, Area { name: format!("{file}: {}", l.label), colours, rock: l.rock, fade: l.fade_m, outline: l.outline.clone() }));
            }
        }
        all.sort_by(|a, b| a.0.cmp(&b.0));
        let all: Vec<Area> = all.into_iter().map(|a| a.1).collect();
        let words: String = all.iter().map(|a| format!("{:?} {:?} {:?} {:?} {:?}\n", a.name, a.colours, a.rock, a.fade, a.outline)).collect();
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
        self.all.iter().filter(|a| !cells.iter().any(|c| near(&a.outline, *c))).map(|a| a.name.clone()).collect()
    }
}

/// An area in a region's metres.
struct Here {
    name: String,
    colours: Colours,
    rock: Option<Rock>,
    /// Whether its seam was said (`AreaLook::seam`).
    seam_said: AtomicBool,
    fade: f64,
    outline: Vec<P2>,
    /// [x0, x1, z0, z1]
    bounds: [f64; 4],
    grid: Grid,
}

/// The areas of a set that concern one region, in its frame, the largest first.
#[derive(Default)]
pub(crate) struct AreaLook {
    all: Vec<Here>,
    stamp: u64,
    /// The region's, once an area concerns it.
    frame: Option<S2Frame>,
    /// How many sides places were held against, of this look alone: the tests run side by side.
    #[cfg(test)]
    walked: std::sync::atomic::AtomicUsize,
}

impl AreaLook {
    /// The look of the region of level-5 cell `home`, whose frame is `frame`.
    pub fn of(areas: &Areas, frame: &S2Frame, home: Cell) -> AreaLook {
        let here = |a: &Area| {
            let outline = local(&a.outline, frame);
            let bounds = outline.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])]);
            Here { name: a.name.clone(), seam_said: AtomicBool::new(false), colours: a.colours, rock: a.rock, fade: a.fade, grid: Grid::of(&outline, a.fade, bounds), outline, bounds }
        };
        AreaLook { all: areas.all.iter().filter(|a| near(&a.outline, home)).map(here).collect(), stamp: areas.stamp, frame: Some(*frame), ..Default::default() }
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// That of the areas it is of.
    pub fn stamp(&self) -> u64 {
        self.stamp
    }

    /// How the place `p` stands to area `a`; None outside its box.
    fn stands(&self, a: &Here, p: P2) -> Option<(bool, f64)> {
        let b = a.bounds;
        if p[0] < b[0] || p[0] > b[1] || p[1] < b[2] || p[1] > b[3] {
            return None;
        }
        let square = a.grid.square(p)?;
        #[cfg(test)]
        self.walked.fetch_add(a.grid.near(square).len(), Ordering::Relaxed);
        Some(a.grid.stands(&a.outline, square, p))
    }

    /// The number of the area whose rock the steep ground at the place (x, z) of the frame has: the smallest that holds it and gives
    /// some, up to its outline. None: no area gives it any.
    pub fn rock_at(&self, p: P2) -> Option<usize> {
        self.all.iter().rposition(|a| a.rock.is_some() && self.stands(a, p).is_some_and(|s| s.0))
    }

    /// Whether an area that gives the steep ground a rock may reach into the box [x0, x1, z0, z1].
    pub fn rock_near(&self, [x0, x1, z0, z1]: [f64; 4]) -> bool {
        let meets = |b: [f64; 4]| b[0] <= x1 && x0 <= b[1] && b[2] <= z1 && z0 <= b[3];
        self.all.iter().any(|a| a.rock.is_some() && meets(a.bounds))
    }

    /// By the area's number, its rock and the place that a slant is measured from, its outline's first corner.
    pub fn rocks(&self) -> impl Iterator<Item = Option<(Rock, P2)>> + '_ {
        self.all.iter().map(|a| Some((a.rock?, a.outline[0])))
    }

    /// What is to be said of area `n`, whose outline crosses steep rock at the place `p`, the first time that is asked: the lines of
    /// its beds break off there, against another area's or plain rock.
    pub fn seam(&self, n: usize, p: P2) -> Option<String> {
        let a = &self.all[n];
        if a.seam_said.swap(true, Ordering::Relaxed) {
            return None;
        }
        let at = self.frame.map(|f| latlon_of_xyz(f.xyz(p[0], p[1])))?;
        Some(format!("{}: its outline crosses steep rock, at {:.5}, {:.5} among others: its beds break off along it", a.name, at[0], at[1]))
    }

    /// The areas that hold the place (x, z) of the frame and have colours, and how much of each.
    pub fn at(self: &Arc<Self>, p: P2) -> Tint {
        let mut of = Vec::new();
        for (n, a) in self.all.iter().enumerate().filter(|a| a.1.colours.iter().any(Option::is_some)) {
            let Some(stands) = self.stands(a, p) else { continue };
            let w = share(stands, a.fade);
            if w > 0.0 {
                of.push((n, w));
            }
        }
        if of.is_empty() { Tint::NONE } else { Tint { look: Some(self.clone()), of } }
    }

    /// What its grids take up [bytes].
    #[cfg(test)]
    pub fn grids(&self) -> usize {
        self.all.iter().map(|a| a.grid.inside.len() + std::mem::size_of_val(&a.grid.lists[..]) + std::mem::size_of_val(&a.grid.sides[..])).sum()
    }

    #[cfg(test)]
    pub fn walked(&self) -> usize {
        self.walked.load(Ordering::Relaxed)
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
    use crate::blend::mix;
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

    /// An entry of beds alone, their slant telling one from another, with a fade that is the colours' alone.
    fn bedded(label: &str, slant_deg: f64, half: f64) -> String {
        entry(label, "", 40.0, &square([0.0; 2], half)).replace("colours: {  }", &format!("rock: Layered(slant_deg: {slant_deg:?})"))
    }

    /// How far the beds of a place lie aslant [deg]; 0 where no area gives them.
    fn slant(look: &AreaLook, p: P2) -> f64 {
        look.rock_at(p).map_or(0.0, |n| {
            let (Rock::Layered(b), _) = look.rocks().nth(n).flatten().expect("an area with rock");
            b.slant_deg
        })
    }

    #[test]
    fn the_smallest_area_with_beds_has_the_word() {
        let (large, small) = (bedded("large", 10.0, 100.0), bedded("small", 20.0, 50.0));
        let red = entry("red", "\"rock\": \"FF0000\"", 0.0, &square([0.0; 2], 25.0));
        let m = middle(cell());
        for all in [[&large, &small, &red], [&red, &small, &large]] {
            let look = here(&[("a.ron", text(&all.map(String::clone)))]);
            let slant = |x: f64| slant(&look, [m[0] + x, m[1]]);
            // (under the red area, which gives none; in the small one; in the large one; outside all)
            assert_eq!([0.0, 40.0, 75.0, 101.0].map(slant), [20.0, 20.0, 10.0, 0.0]);
            assert!(look.rock_at([m[0] + 5000.0, m[1]]).is_none());
        }
    }

    #[test]
    fn beds_do_not_fade_and_give_no_colour() {
        let look = here(&[("a.ron", text(&[bedded("one", 10.0, 100.0)]))]);
        let m = middle(cell());
        for (d, want) in [(0.01, 10.0), (20.0, 10.0), (-0.01, 0.0)] {
            assert_eq!(slant(&look, [m[0] - 100.0 + d, m[1]]), want, "{d} m inside");
        }
        let t = look.at(m);
        assert!(t.is_none() && t.colour(Tone::Rock, CODE) == CODE);
        assert!(!look.is_empty());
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
        // Nor in its box, far from the outline on either side of it.
        assert_eq!(look.at([m[0] + 480.0, m[1] + 480.0]).colour(Tone::Rock, CODE), CODE);
        close(look.at(m).colour(Tone::Rock, CODE), [1.0, 0.0, 0.0, 1.0], 1e-6);
        assert_eq!(look.walked(), 0);
        // In the fade every colour comes of one walk, along the sides near by alone.
        let t = look.at([m[0] + 480.0, m[1]]);
        assert!(t.colour(Tone::Rock, CODE) != CODE && t.colour(Tone::Hill, CODE) != CODE);
        assert!((1..400).contains(&look.walked()), "{} sides", look.walked());
        assert_eq!(Tint::NONE.colour(Tone::Rock, CODE), CODE);
    }

    /// The grid over an area gives every place what a walk along the whole outline gives it, to the bit: over a round
    /// outline and a jagged one of as many corners as there may be, a plain square and one without a fade; in and out,
    /// at the corners, on both sides of the outline and in squares of each kind.
    #[test]
    fn the_grid_gives_what_the_whole_outline_gives() {
        let round = |r: &dyn Fn(usize) -> f64| -> Vec<P2> {
            let at = |i: usize| (i as f64 / 4096.0 * std::f64::consts::TAU).sin_cos();
            (0..4096).map(|i| latlon([r(i) * at(i).1, r(i) * at(i).0])).collect()
        };
        let mut seed = 0x10CA7Eu64;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut turned = square([0.0; 2], 900.0);
        turned[0] = latlon([-1100.0, -700.0]);
        for (what, ring, fade) in [
            ("round", round(&|_| 3000.0), 40.0),
            ("jagged", round(&|i| if i % 2 == 0 { 3000.0 } else { 1800.0 }), 40.0),
            ("a long fade", round(&|i| 2500.0 + 400.0 * (i as f64 / 90.0).sin()), 900.0),
            ("four corners", turned.clone(), 40.0),
            ("no fade", turned, 0.0),
        ] {
            let look = here(&[("a.ron", text(&[entry("one", "\"rock\": \"FF0000\"", fade, &ring)]))]);
            let a = &look.all[0];
            let b = a.bounds;
            let mut places: Vec<P2> = (0..20_000).map(|_| [b[0] - 50.0 + next() * (b[1] - b[0] + 100.0), b[2] - 50.0 + next() * (b[3] - b[2] + 100.0)]).collect();
            for (i, c) in a.outline.iter().enumerate() {
                let d = a.outline[(i + 1) % a.outline.len()];
                places.push(*c);
                for _ in 0..(20_000 / a.outline.len()) {
                    let (t, off) = (next(), (next() - 0.5) * 2.2 * fade.max(1.0));
                    let long = dist(*c, d);
                    places.push([c[0] + t * (d[0] - c[0]) - off * (d[1] - c[1]) / long, c[1] + t * (d[1] - c[1]) + off * (d[0] - c[0]) / long]);
                }
            }
            let mut kinds = [0; 3];
            for p in places {
                let want = share(stands(&a.outline, p), a.fade);
                let got = look.at(p).of.first().map_or(0.0, |w| w.1);
                assert_eq!(got.to_bits(), want.to_bits(), "{what}: {got} for {want} at {p:?}");
                if let Some(k) = a.grid.square(p) {
                    kinds[if a.grid.near(k).is_empty() { a.grid.inside[k] as usize } else { 2 }] += 1;
                }
            }
            println!("{what}: places in squares outside, inside and near the outline: {kinds:?}; {} squares, {} sides listed", a.grid.inside.len(), a.grid.sides.len());
            assert!(kinds.iter().all(|k| *k > 100) || what == "a long fade" || what == "jagged", "{what}: {kinds:?}");
            assert!(a.grid.inside.len() <= SQUARES * SQUARES);
        }
    }

    fn dist(a: P2, b: P2) -> f64 {
        (a[0] - b[0]).hypot(a[1] - b[1])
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
        // (beds are of the look, and one setting told from another)
        let beds = |slant: f64| areas(&[("a.ron", text(&[bedded("one", slant, 100.0)]))]).stamp();
        assert!(beds(10.0) == beds(10.0) && beds(10.0) != beds(11.0) && beds(10.0) != 0);
        // None: no look, and one that gives a kind of ground alone.
        let yard = "(drawn_from: \"a test\", look: [(label: \"a yard\", ground: Rock, outline: [(45.0, 10.0), (45.0, 10.1), (45.1, 10.1)])])";
        for none in [areas(&[]), areas(&[("a.ron", yard.to_string())])] {
            assert!(none.is_empty() && none.stamp() == 0);
        }
        assert!(one != 0 && here(&[]).is_empty());
    }
}
