//! The lot as the code builds it today, held by hashes: what the lot's record must give
//! back to the bit when the lot is written as data (`docs/superpowers/specs/
//! 2026-12-24-lot-on-bricks-design.md`, "The self-test and the roadster's trace").
//!
//! Each part has its own hash, so a change names the part it touched:
//! - the obstacles, in their written order (the contact model keys its memory by index);
//! - the cones: the lot's and the yard's, in order, with the slalom's and the lot's
//!   counts;
//! - the parked cars: the collider's spot, the drawn spot, turn, kind and colour;
//! - the starts and the spawn;
//! - what is drawn from the layout alone: lines, arrows, islands, poles, shrubs, circle;
//! - the raised ground's features, every figure of each (kerb faces 12 mm wide fall
//!   between any grid's points), the lot's own ground made of them, and whether the
//!   layout has a broad phase;
//! - the places: every figure of the training area's, the loop's and the yard's pieces,
//!   fields, yards and bounds, in the order the terrain asks them;
//! - the courses the runs read (`courses::courses`): steps, stations, cones, boxes, spots;
//! - the ground on a 0.5 m grid over the whole deck: height and friction; the ground,
//!   height and friction under a wheel at the surface, above it and below it; the flat
//!   region of each cell; which place holds the point, for the terrain, for a reset
//!   (`training::place_at`) and for the cones (`layout::place_bounds`).
//!
//! Numbers are hashed as their f64 bits (FNV-1a over 64-bit words, as the roadster's
//! regression trace); records as their `Debug` text, which writes every f64 so it reads
//! back to the same bits. Any change in any value, however small, shows. A hash here is
//! changed only by a change that means to change the lot, with its reason in the commit.
//!
//! The figures come from the platform's maths library (sines and cosines of the cones'
//! circle, the bumps, the arcs), whose last bits differ between macOS and Linux
//! (`docs/developing.md`), so the hashes are of a macOS arm64 build and checked there. On
//! every system the same values are held within a tolerance too (`NEAR`, `near.rs`).
//!
//! A hash that changes is judged by its values: `M7_LOT_DUMP=DIR cargo test --release -p
//! m7-app lot_guard` writes every part but the grid as text (`DIR/<part>.txt`), at the old
//! commit and at the new, and a diff shows what moved. The records' text carries their
//! types' names and their derived data (broad phases): a renamed field shows there as
//! such, a changed figure as a changed number. Meant for `--release`.

use crate::layout::{place_bounds, Layout, ObstacleKind, Shape};
use crate::near::{differs, measure, Kept, Near, EXACT_HERE};
use crate::training::{self, Area, LotTerrain};
use m7_physics::terrain::{Ground, Terrain};

/// FNV-1a over 64-bit words, and with `M7_LOT_DUMP` set the same values written out as
/// text (one a line), to be compared with a diff.
pub(crate) struct Hash(pub(crate) u64, Option<String>, Near);

impl Hash {
    fn new() -> Hash {
        Hash::with_text(std::env::var_os("M7_LOT_DUMP").is_some())
    }
    fn with_text(text: bool) -> Hash {
        Hash(
            0xcbf2_9ce4_8422_2325,
            text.then(String::new),
            Near::default(),
        )
    }
    fn mix(&mut self, w: u64) {
        for b in w.to_le_bytes() {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    fn word(&mut self, w: u64) {
        self.mix(w);
        self.2.word(w);
        if let Some(t) = &mut self.1 {
            t.push_str(&format!("{w}\n"));
        }
    }
    fn f(&mut self, v: f64) {
        self.mix(v.to_bits());
        self.2.f(measure(v));
        if let Some(t) = &mut self.1 {
            t.push_str(&format!("{v:?}\n"));
        }
    }
    fn p(&mut self, p: [f64; 2]) {
        self.f(p[0]);
        self.f(p[1]);
    }
    fn n(&mut self, n: usize) {
        self.word(n as u64);
    }
    fn s(&mut self, s: &str) {
        self.mix(s.len() as u64);
        for b in s.bytes() {
            self.mix(b as u64);
        }
        self.2.text(s);
        if let Some(t) = &mut self.1 {
            t.push_str(s);
            t.push('\n');
        }
    }
    fn ground(&mut self, g: Ground) {
        self.f(g.mu_scale);
        self.f(g.tyre_most);
        self.word(g.slide as u64);
        match g.soil {
            None => self.word(0),
            Some(s) => {
                self.word(1);
                for v in [
                    s.n,
                    s.k_c,
                    s.k_phi,
                    s.c,
                    s.phi,
                    s.k_shear,
                    s.unload_k0,
                    s.unload_a,
                    s.steel_mu,
                    s.depth,
                    s.thrown,
                ] {
                    self.f(v);
                }
            }
        }
    }
}

fn kind_word(k: ObstacleKind) -> u64 {
    match k {
        ObstacleKind::Wall => 0,
        ObstacleKind::Pole => 1,
        ObstacleKind::Shrub => 2,
        ObstacleKind::ParkedCar => 3,
        ObstacleKind::Rail => 4,
        ObstacleKind::Barrier => 5,
    }
}

pub(crate) fn obstacles(l: &Layout) -> Hash {
    let mut h = Hash::new();
    h.n(l.obstacles.len());
    for o in &l.obstacles {
        h.word(kind_word(o.kind));
        match o.shape {
            Shape::Circle { c, r } => {
                h.word(0);
                h.p(c);
                h.f(r);
            }
            Shape::Aabb { c, half } => {
                h.word(1);
                h.p(c);
                h.p(half);
            }
            Shape::Turned { .. } => unreachable!("nothing of the lot is"),
            Shape::Segment { a, b, r, y } => {
                h.word(2);
                h.p(a);
                h.p(b);
                h.f(r);
                h.p(y);
            }
        }
    }
    h
}

pub(crate) fn cones(l: &Layout) -> Hash {
    let mut h = Hash::new();
    h.n(l.cones.len());
    h.n(l.slalom_cones);
    h.n(l.lot_cones);
    for &c in &l.cones {
        h.p(c);
    }
    h
}

pub(crate) fn parked(l: &Layout) -> Hash {
    let mut h = Hash::new();
    h.n(l.parked.len());
    for c in &l.parked {
        h.p(c.c);
        h.p(c.at);
        h.f(c.yaw);
        h.s(c.kind.name());
        h.n(c.colour);
    }
    h
}

pub(crate) fn starts(l: &Layout) -> Hash {
    let mut h = Hash::new();
    h.p(l.spawn.0);
    h.f(l.spawn.1);
    h.n(l.starts.len());
    for (name, p, yaw) in &l.starts {
        h.s(name);
        h.p(*p);
        h.f(*yaw);
    }
    h
}

pub(crate) fn drawn(l: &Layout) -> Hash {
    let mut h = Hash::new();
    h.n(l.lines.len());
    for &(a, b) in &l.lines {
        h.p(a);
        h.p(b);
    }
    h.n(l.arrows.len());
    for a in &l.arrows {
        h.p(a.c);
        h.f(a.yaw);
    }
    h.n(l.islands.len());
    for &(a, b, r) in &l.islands {
        h.p(a);
        h.p(b);
        h.f(r);
    }
    h.n(l.poles.len());
    for &(p, r, lit) in &l.poles {
        h.p(p);
        h.f(r);
        h.word(lit as u64);
    }
    h.n(l.shrubs.len());
    for &s in &l.shrubs {
        h.p(s);
    }
    h.p(l.circle_centre);
    h.f(l.circle_radius);
    h.f(l.wall_thickness);
    h
}

/// A record as its `Debug` text.
fn text(h: &mut Hash, v: &dyn std::fmt::Debug) {
    h.s(&format!("{v:?}"));
}

pub(crate) fn features(l: &Layout) -> Hash {
    let mut h = Hash::new();
    h.n(l.ground.len());
    for g in &l.ground {
        text(&mut h, g);
    }
    h.word(l.grid.is_some() as u64);
    text(&mut h, &l.terrain().lot);
    h
}

pub(crate) fn places(t: &LotTerrain) -> Hash {
    let mut h = Hash::new();
    h.n(t.areas.len());
    for a in &t.areas {
        text(&mut h, a);
    }
    h
}

pub(crate) fn course_records(l: &Layout) -> Hash {
    let mut h = Hash::new();
    let cs = crate::courses::courses(l.lot_cones);
    h.n(cs.len());
    for c in &cs {
        text(&mut h, c);
    }
    h
}

/// The deck in the lot's metres: x from -282.5 to 527.5, z from -170 to 250 (810 m by
/// 420 m round the places, which reach x -275 to 520 and z -165 to 245).
const DECK: [f64; 4] = [-282.5, 527.5, -170.0, 250.0];
/// The grid's step [m].
const STEP: f64 = 0.5;

pub(crate) fn ground(t: &LotTerrain) -> Hash {
    // (Not written out: a line per figure would be about 30 million lines.)
    let mut h = Hash::with_text(false);
    let nx = ((DECK[1] - DECK[0]) / STEP).round() as usize;
    let nz = ((DECK[3] - DECK[2]) / STEP).round() as usize;
    h.n(nx);
    h.n(nz);
    // (A place as its index in the terrain's list, or none: the lot.)
    let index = |a: Option<&Area>| match a {
        None => 0,
        Some(a) => {
            1 + t
                .areas
                .iter()
                .position(|b| b.bounds == a.bounds)
                .expect("a place of the terrain's list") as u64
        }
    };
    for k in 0..=nz {
        let z = DECK[2] + k as f64 * STEP;
        for i in 0..=nx {
            let x = DECK[0] + i as f64 * STEP;
            let y = t.height(x, z);
            h.f(y);
            h.f(t.mu_scale(x, z));
            for at in [y, y + 0.5, y - 0.5, f64::INFINITY] {
                h.f(t.height_near(x, z, at));
                h.f(t.mu_near(x, z, at));
                h.ground(t.ground_near(x, z, at));
            }
            match t.flat_region(x, x + STEP, z, z + STEP) {
                None => h.word(0),
                Some(f) => {
                    h.word(1);
                    h.f(f);
                }
            }
            h.word(index(t.area_at(x, z)));
            h.word(index(training::place_at(x, z)));
            h.word(Area::covers(x, z) as u64);
            for b in place_bounds([x, z]) {
                h.f(b);
            }
        }
    }
    h
}

/// The hashes of today's lot, one per part: of a macOS arm64 build of main 5f18fa67, the
/// platform whose maths library they come from. Every part but `courses` and `parked` is as
/// it was on train 10 (6716a400); `courses` moved with train 6b (ec0cdf9a), whose courses keep R's
/// ways as `Way` and dropped `hollow` (R's spots ask the ground by point). `parked` moved
/// with train 7 (f8856a4e), which renamed the parked kinds: its dump differs from the one
/// before in the kinds' names alone (van to berta, saloon to paciosa, sport_saloon to
/// lepre: 56 lines, nothing else). `parked` moved again on 29 December 2026, when the parked van
/// took the name of il Bus: berta to bus in 15 lines, nothing else. And once more that day,
/// when la Lepre took the size of her form, 3.886 m for 3.860: she stands 1.3 cm further along her bay (13 lines).
/// And on 30 December 2026, when la Paciosa got the length of her series, 4.34 m: her 28 parked bodies stand 3.5 cm further in.
/// `places` and `ground` moved on 31 December 2026, with the ground under the tyres and with no other part:
/// a soil says what a rolling tyre throws aside;
/// gravel, verges, dry grass and the yard have a friction of their own, how a tyre slides on them and
/// how much of a sticky tyre counts there;
/// the land beside the Loop is 3 cm of loose earth.
pub(crate) const GOLDEN: [(&str, u64); 9] = [
    ("obstacles", 0xadb7953b568019a2),
    ("cones", 0x203d9383c88c865a),
    ("parked", 0x44b91484b244fe12),
    ("starts", 0x3ed36ec0f7da7848),
    ("drawn", 0x6967e2e7715cd6c7),
    ("features", 0x5e20d962fb7b2fb9),
    ("places", 0x7bec467e0d5ecf75),
    ("courses", 0x96d96dff148d2bf3),
    ("ground", 0x007b942a7d923f75),
];

/// The same parts as averages, for every system (`near.rs`), of the build whose hashes hold.
const NEAR: [(&str, Kept); 9] = [
    (
        "obstacles",
        (5808005511742765086, [76.89911376537502, 38.693859972286255]),
    ),
    ("cones", (17912353229609985437, [71.125, 35.58865585223293])),
    (
        "parked",
        (3482383947953439534, [4.927516651660034, 2.28355183676048]),
    ),
    (
        "starts",
        (
            14475337616434930783,
            [7.1637310343870775, 2.086448241339443],
        ),
    ),
    (
        "drawn",
        (
            3721240815484329246,
            [-0.13693777378760838, 0.15874251020002633],
        ),
    ),
    (
        "features",
        (
            4918610851356907212,
            [0.8535294386236462, 0.7024242694729348],
        ),
    ),
    (
        "places",
        (
            12122413683534548875,
            [3.517834967198867, 1.7555705433590583],
        ),
    ),
    (
        "courses",
        (
            13295489061485022132,
            [42.153319150552775, 21.11282601237981],
        ),
    ),
    (
        "ground",
        (
            11145698082617055322,
            [319.71058639416015, 159.86177515770942],
        ),
    ),
];
/// How far the averages may be [m, mostly]: the last digit of a place past 512 m is 1.1e-13 m,
/// and this is about ten of them (assumed margin; with a portable maths library in place of
/// macOS's no value of the lot moved at all).
const NEAR_TOLERANCE: f64 = 1e-12;

/// What of `part` is not today's: its values on every system, its hash where that is of.
pub(crate) fn not_todays(part: &str, have: &Hash) -> Option<String> {
    let was = NEAR.iter().find(|x| x.0 == part).unwrap().1;
    let want = GOLDEN.iter().find(|x| x.0 == part).unwrap().1;
    let now = have.2.kept();
    println!(
        "    (\"{part}\", 0x{:016x}), (\"{part}\", {now:?}),",
        have.0
    );
    differs(now, was, NEAR_TOLERANCE)
        .map(|e| format!("{part}: {e}"))
        .or_else(|| {
            (EXACT_HERE && want != have.0)
                .then(|| format!("{part}: 0x{:016x}, held 0x{want:016x}", have.0))
        })
}

#[test]
fn the_lot_is_the_lot_of_today_to_the_bit() {
    let l = Layout::parking_lot();
    let t = l.terrain();
    let got = [
        ("obstacles", obstacles(&l)),
        ("cones", cones(&l)),
        ("parked", parked(&l)),
        ("starts", starts(&l)),
        ("drawn", drawn(&l)),
        ("features", features(&l)),
        ("places", places(&t)),
        ("courses", course_records(&l)),
        ("ground", ground(&t)),
    ];
    let dump = std::env::var_os("M7_LOT_DUMP").map(std::path::PathBuf::from);
    let mut wrong = Vec::new();
    for ((name, _), (named, part)) in GOLDEN.iter().zip(got.iter()) {
        assert_eq!(name, named, "the golden table and the parts in one order");
        if let (Some(dir), Some(t)) = (&dump, &part.1) {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(format!("{name}.txt")), t).unwrap();
        }
        wrong.extend(not_todays(name, part));
    }
    assert!(
        wrong.is_empty(),
        "the lot differs from today's in: {}",
        wrong.join("; ")
    );
}

/// One cone of 56 moved by a millionth of a millimetre is outside the tolerance.
#[test]
fn a_moved_cone_is_outside_the_tolerance() {
    let mut l = Layout::parking_lot();
    l.cones[40][1] += 1e-9;
    let e = differs(cones(&l).2.kept(), NEAR[1].1, NEAR_TOLERANCE);
    println!("{e:?}");
    assert!(e.is_some_and(|e| e.contains("apart")));
}

/// The counts the design note gives, so a hash that changes with them says why.
#[test]
fn the_lot_has_the_counts_of_the_design_note() {
    let l = Layout::parking_lot();
    assert_eq!(l.parked.len(), 54 + 2, "54 cars in the bays, the yard's 2");
    assert_eq!(l.lot_cones, 23);
    assert_eq!(l.cones.len(), 23 + 33, "the lot's 23, the yard's 33");
    assert_eq!(l.starts.len(), 50);
    assert_eq!(l.ground.len(), 15);
    // The walls' first pieces, the cars, the poles and shrubs, the walls' second pieces,
    // the loop's posts, the yard's cars: in that order.
    let k: Vec<ObstacleKind> = l.obstacles.iter().map(|o| o.kind).collect();
    assert!(k[0..4].iter().all(|&k| k == ObstacleKind::Wall));
    assert!(k[4..58].iter().all(|&k| k == ObstacleKind::ParkedCar));
    assert!(k[58..94]
        .iter()
        .all(|&k| k == ObstacleKind::Pole || k == ObstacleKind::Shrub));
    assert!(k[94..97].iter().all(|&k| k == ObstacleKind::Wall));
    assert!(k[97..99].iter().all(|&k| k == ObstacleKind::Pole));
    assert!(k[99..101].iter().all(|&k| k == ObstacleKind::ParkedCar));
}
