//! The physics height field over a baked scene: exact road ribbons on top of a 2 m terrain
//! grid, with the ground blended to the road edges (cut / fill), baked junction patches,
//! bridge decks and tunnels as extra levels, and the road surface roughness.
//!
//! Roads: each ribbon is a chain of cross-sections (centre, unit right normal, height,
//! gradient, widths, crossfall). Between two sections the surface is the ruled quad
//! `P(t, d) = C(t) + d N(t)` with `C`, `N` interpolated linearly, so the lateral coordinate
//! `d` and the distance `s` are continuous everywhere (also across sections); the centre
//! height is a cubic Hermite in `s` (C1), and the cross-section adds the crown, the
//! superelevation and a small drop from the asphalt edge to the gravel verge. A point is
//! located by inverting the quad (a quadratic in `t`) and walking to the neighbouring quad
//! until `t` is in [0, 1]; a uniform cell index gives the starting quad, so a lookup is
//! O(1).
//!
//! Composition of the ground (the base level), roads in priority order (0 = highest):
//! inside a road's formation (asphalt + verge) the height is that road's surface; outside
//! every formation it is the natural ground. Each road's embankment then pulls the result
//! towards its formation edge with a slope of at most `EMBANK_SLOPE` (a smooth clamp),
//! fading out between `BLEND0` and `BLEND1` metres from the edge; where the baker put a
//! retaining wall the cut face is near vertical instead. Ribbons do not overlap outside
//! junctions: wherever two ribbons come close the baker made a junction patch, a baked
//! height and paved-area raster that replaces this composition inside its rectangle and
//! is blended back to it over a border band.
//!
//! Structures cut a ribbon's formation: over a bridge or through a tunnel the base level is
//! the real ground (the valley, the hill), and the road there is a level of its own (the
//! deck, the tunnel floor) within the structure's half widths. `Terrain::height` returns
//! the top level; `height_near(x, z, y)` returns the highest level not more than
//! `LEVEL_MARGIN` above `y` (else the lowest): a wheel on a deck stays on the deck, a car
//! that drops off it lands on the ground below, a car in a tunnel drives on the tunnel
//! floor under the hill. Parapets and bore walls are solid through the app's wall contact.
//!
//! Ground made once as triangles (`ground`, stage 1: the railway's bed) is one more level:
//! its highest ground at or under `y + LEVEL_MARGIN` is felt where it is higher than the
//! level picked. A car on a rail bridge's bed rides on it, a car on the road under the
//! bridge does not feel the bed over it.

use crate::format::{flags, surf, Cover, CoverGrid, Grid, Island, Patch, RoadKind, RoadSample, Scene, StructKind};
use crate::rough::Roughness;
use m7_physics::{Ground, Moisture, SoilKind, Terrain};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, AtomicU8, Ordering};

/// Steepest cut / fill slope next to a road (rise / run; about 1 : 1.5).
pub const EMBANK_SLOPE: f64 = 0.65;
/// Slope of a retaining wall face or a tunnel portal face (near vertical).
pub const WALL_SLOPE: f64 = 40.0;
/// The embankment fades into the natural ground between these distances from the
/// formation edge [m].
pub const BLEND0: f64 = 14.0;
/// Half width of the railway's formation (a road's embankment fades out before it) [m].
pub const RAIL_HALF: f64 = 3.5;
/// Shortest fade of a road's embankment beside the railway [m].
pub const RAIL_FADE: f64 = 6.0;
/// Rail top above the track's formation level [m].
pub const RAIL_TOP: f64 = 0.60;
/// At a level crossing the ground off the asphalt is at most the rails' tops within this
/// distance of the track [m], rising at `XING_EASE` beyond it and past the crossing's ends,
/// which run `XING_EXT` m past the asphalt.
const XING_HALF: f64 = 3.0;
const XING_EASE: f64 = 0.5;
const XING_EXT: f64 = 6.0;
/// The cap is blended in over this width past the asphalt's edge [m].
const XING_EDGE: f64 = 0.2;

/// A level crossing: the track's centre line through it with the rails' tops' level
/// (x, y, z), extended `XING_EXT` m past the asphalt both ways; the road crossed, the
/// crossing's centre, the road's direction there, its asphalt half widths, bounding box
/// of its reach (x0, x1, z0, z1).
#[derive(Clone, Debug)]
pub struct Crossing {
    pub pts: Vec<[f64; 3]>,
    pub road: usize,
    pub centre: [f64; 2],
    pub road_dir: [f64; 2],
    pub hw: [f64; 2],
    pub bb: [f64; 4],
}

/// Half the length and width of the hut beside a level crossing [m], and how far its middle stands
/// from the track (chosen).
pub const HUT: [f64; 2] = [1.25, 0.95];
const HUT_ASIDE: f64 = 4.2;

impl Crossing {
    /// The direction of the track.
    pub fn along(&self) -> [f64; 2] {
        let (a, b) = (self.pts[0], self.pts[self.pts.len() - 1]);
        let l = (b[0] - a[0]).hypot(b[2] - a[2]).max(1e-9);
        [(b[0] - a[0]) / l, (b[2] - a[2]) / l]
    }

    /// Where its hut stands: beside the track, the nearest place to the road that is off every
    /// road, track and house; `None` if there is none within 20 m of the road.
    pub fn hut(&self, t: &SceneTerrain, s: &Scene) -> Option<[f64; 2]> {
        let u = self.along();
        let sin = (self.road_dir[0] * u[1] - self.road_dir[1] * u[0]).abs().max(0.3);
        let past = self.hw[0].max(self.hw[1]) / sin + 6.0;
        let free = |c: &[f64; 2]| {
            let around = (0..9).map(|i| [(i % 3) as f64 - 1.0, (i / 3) as f64 - 1.0].map(|f| 1.4 * f)).map(|q| {
                let (a, b) = (HUT[0] * q[0], HUT[1] * q[1]);
                [c[0] + a * u[0] - b * u[1], c[1] + a * u[1] + b * u[0]]
            });
            let track = |p: [f64; 2]| s.railway.iter().flat_map(|l| &l.pts).any(|q| (q[0] - p[0]).hypot(q[2] - p[1]) < 2.4);
            around.into_iter().all(|p| t.formation_gap(p[0], p[1]) > 0.3 && !track(p) && !s.buildings.iter().any(|b| crate::backfill::inside_ring(&b.pts, p)))
        };
        let at = |k: usize| {
            let (off, a, b) = (past + 2.0 * (k / 4) as f64, [1.0, -1.0][k / 2 % 2], [1.0, -1.0][k % 2]);
            [0, 1].map(|d| self.centre[d] + a * off * u[d] + b * HUT_ASIDE * [-u[1], u[0]][d])
        };
        (0..32).map(at).find(free)
    }

    /// The barrier and the crossed boards of the two ways up to it, on the traffic's right (on its left
    /// where the right has no room at all): beside the road's edge, on the ground at its level, off
    /// every road, track and house, with no wall between. Where there is no room they stand further
    /// from the track, the boards behind the barrier; `None`: no room within `POSTS` of it.
    pub fn posts(&self, t: &SceneTerrain, s: &Scene) -> [Option<[Stand; 2]>; 2] {
        let line = |a: [f64; 2], b: [f64; 2], p: [f64; 2]| {
            let v = [b[0] - a[0], b[1] - a[1]];
            let f = (((p[0] - a[0]) * v[0] + (p[1] - a[1]) * v[1]) / (v[0] * v[0] + v[1] * v[1]).max(1e-12)).clamp(0.0, 1.0);
            (p[0] - a[0] - f * v[0]).hypot(p[1] - a[1] - f * v[1])
        };
        let near = |p: &[f64; 2]| (p[0] - self.centre[0]).hypot(p[1] - self.centre[1]) < POSTS + 20.0;
        let track: Vec<_> = s.railway.iter().flat_map(|l| l.pts.windows(2)).map(|w| [[w[0][0], w[0][2]], [w[1][0], w[1][2]]]).filter(|w| w.iter().any(near) || line(w[0], w[1], self.centre) < POSTS).collect();
        let off_track = |p: [f64; 2]| track.iter().map(|w| line(w[0], w[1], p)).fold(f64::INFINITY, f64::min);
        let walls: Vec<_> = s.walls.iter().filter(|w| w.kind != crate::format::wall::KERB).flat_map(|w| w.pts.windows(2).map(|e| (e[0], e[1], 0.5 * w.thick))).filter(|w| near(&w.0) || near(&w.1)).collect();
        let paved = |p: [f64; 2]| t.hits(p[0], p[1]).iter().flatten().any(|h| h.beyond == 0.0 && h.d.abs() < h.lat.asphalt(h.d) + 0.1) || t.patch_sdf(p[0], p[1]).is_some_and(|q| q.1 < 0.1);
        let q = &s.roads[self.road].samples;
        let off = |i: &usize| (q[*i].p[0] - self.centre[0]).hypot(q[*i].p[1] - self.centre[1]);
        let here = (0..q.len()).min_by(|a, b| off(a).total_cmp(&off(b))).unwrap_or(0);
        // (`wide`: how far the thing itself reaches)
        let stand = |i: usize, side: f64, past: [f64; 3], wide: f64| {
            let r = &q[i];
            let half = r.hw[(side > 0.0) as usize];
            let out = r.n.map(|n| side * n);
            past.into_iter().find_map(|d| {
                let at = |d: f64| [0, 1].map(|k| r.p[k] + (half + d) * out[k]);
                let p = at(d);
                let level = |p: [f64; 2]| (t.height_at_bare(p[0], p[1]) - r.y).abs() < LEVEL_POST;
                let clear = |p: [f64; 2], by: f64| walls.iter().all(|w| line(w.0, w.1, p) > w.2 + by);
                let free = level(p) && !paved(p) && off_track(p) > OFF_TRACK && clear(p, wide) && [0.0, 0.33, 0.67].iter().all(|f| clear(at(f * d), 0.0)) && !s.buildings.iter().any(|b| crate::backfill::inside_ring(&b.pts, p));
                free.then_some(Stand { at: p, out, half })
            })
        };
        [-1i64, 1].map(|dir| {
            let on = |from: f64| {
                let sum = |i: &usize| (q[*i].s - q[here].s).abs();
                let all: Vec<usize> = if dir > 0 { (here..q.len()).collect() } else { (0..=here).rev().collect() };
                all.into_iter().filter(move |i| (from..POSTS).contains(&sum(i))).map(move |i| (i, sum(&i)))
            };
            // (traffic comes towards the track: its right is the left of the way out)
            [-(dir as f64), dir as f64].into_iter().find_map(|side| {
                let (gate, s) = on(0.0).find_map(|(i, s)| Some((stand(i, side, [0.7, 0.5, 0.35], 0.25)?, s)))?;
                let boards = on(s + 1.5).find_map(|(i, _)| stand(i, side, [1.1, 0.9, 0.7], 0.35))?;
                Some([gate, boards])
            })
        })
    }
}

/// How far from a level crossing's middle, along the road, its barriers and boards may stand, how far
/// from a track at least (a gate stands 3 m from the nearer rail), and how much over or under the
/// road's line [m] (chosen).
const POSTS: f64 = 60.0;
const OFF_TRACK: f64 = 3.7;
const LEVEL_POST: f64 = 0.5;

/// Where a barrier or a sign of a level crossing stands: the place, the way to it square from the
/// road's line, and the road's half width there [m].
#[derive(Clone, Copy, Debug)]
pub struct Stand {
    pub at: [f64; 2],
    pub out: [f64; 2],
    pub half: f64,
}

/// Within this distance of a tunnel portal a road whose embankment would fade over the
/// track is held by a vertical retaining wall at its formation edge instead [m].
pub const PORTAL_APPROACH: f64 = 40.0;
/// Width over which the ground meets the natural ground at such a wall's foot [m].
const HOLD_FADE: f64 = 0.25;
pub const BLEND1: f64 = 24.0;
/// Rounding of the crown (the |d| kink) [m].
const CROWN_ROUND: f64 = 0.5;
/// The gravel verge lies this much below the asphalt edge, reached over `VERGE_EDGE` m.
pub const VERGE_DROP: f64 = 0.04;
pub const VERGE_EDGE: f64 = 0.4;
/// Paint: edge and centre line width [m] and their friction.
pub const LINE_W: f64 = 0.15;
pub const PAINT_MU: f64 = 0.9;
pub const VERGE_MU: f64 = 0.6;
/// Centre-line dash pattern (Italian extra-urban roads: 4.5 m line, 7.5 m gap).
pub const DASH: f64 = 4.5;
pub const DASH_PERIOD: f64 = 12.0;
/// A level counts as "under" a point up to this far above it [m].
pub const LEVEL_MARGIN: f64 = 0.6;
/// Kerb face width of raised islands [m] (a square kerb with rounded arrises).
pub const KERB_EDGE: f64 = 0.03;
/// Depth of a bridge deck below its surface [m] (the ground under a deck stays at least
/// this far below it).
pub const DECK: f64 = 1.2;
/// Kerb of a pavement (`RoadSample::kerb`, `Patch::kerb`): its upstand above the asphalt
/// edge [m] and the width of its rounded arris [m] (the face rises over this with a
/// smoothstep: near vertical, finite slope for the tyre's enveloping contact).
pub const KERB_UP: f64 = 0.12;
pub const KERB_CHAMFER: f64 = 0.03;
/// Friction of stone setts / paving stones and of a pavement top, relative to dry asphalt.
/// The setts' 0.85 is an **estimate**: a tyre's friction on dry granite setts has not been
/// found published. Pendulum slip tests of textured granite paving (makers' data sheets:
/// a rubber slider, not a tyre) read about 0.9 dry and 0.6 to 0.75 wet in their own units,
/// polished granite far lower when wet.
pub const STONE_MU: f64 = 0.85;
pub const PAVEMENT_MU: f64 = 0.8;
/// A square's paving (`paint::SQUARE`, `PAVEMENT`, `SETTS`) starts this far past a street's
/// asphalt edge [m]: the junction surface is drawn so, and the tyres feel a square paved in
/// setts as stone from there.
pub const SQUARE_EDGE: f64 = 0.3;
/// A stone street's long waves: ISO 8608 `Gd(n0)` [m^3], class C (its band's middle).
/// Basis: a published survey of stone pavements' profiles, which fall in classes C to E
/// (of 54 profiles 20 in C, 28 in D, 6 in E); **assumed**: a kept village street is at the
/// smooth end. The scene's own waves (`RoughSpec::gd0`, the asphalt's) are scaled to it.
pub const STONE_GD0: f64 = 256e-6;
/// A point of a street's setts asked for near a station takes the terrain's own answer
/// when that lies within this far of it along the street [m], else the section at the
/// station carried straight on (`SceneTerrain::sett_place_on`).
pub const SETT_NEAR: f64 = 8.0;
/// A street's (`RoadKind::Street`) embankment fades out over this distance from its
/// formation edge [m] (houses stand close).
pub const STREET_BLEND: f64 = 6.0;
/// Cell of the finest terrain mesh, its nodes at world multiples of it [m] (`natural`).
pub const MESH_CELL: f64 = 2.0;
/// Width over which roughness fades out past the asphalt edge [m].
const ROUGH_EDGE: f64 = 0.3;

/// Most ribbons that can reach one point.
pub const MAX_HITS: usize = 8;
pub const NO_GAP: u16 = u16::MAX;
/// Beyond a retaining wall's ends the cut eases back to its open slope over this [m].
pub const WALL_TAPER: f64 = 10.0;

/// Gaps between two retaining walls on one side up to this long are walled through: the
/// cut stays a vertical face held by a wall (`SceneTerrain::taper_walls`), no slot of
/// eased ground between two wall ends [m].
pub const WALL_BRIDGE: f64 = 12.0;

/// `Lateral::wallw` per section: 1 where the section has the wall flag of that side (or
/// lies in a gap of at most `WALL_BRIDGE` m between two such, not crossing a structure or
/// a closed section: `open(i)`), falling linearly to 0 over `WALL_TAPER` m of stations
/// from the nearest that has.
pub(crate) fn wall_weights(ss: &[RoadSample], open: &dyn Fn(usize) -> bool) -> Vec<[f32; 2]> {
    let n = ss.len();
    let mut out = vec![[0.0f32; 2]; n];
    for (k, flag) in [flags::WALL_LEFT, flags::WALL_RIGHT].into_iter().enumerate() {
        let mut on: Vec<bool> = ss.iter().map(|q| q.flags & flag != 0).collect();
        let mut i = 0;
        while i < n {
            if on[i] {
                i += 1;
                continue;
            }
            let j = (i..n).find(|&j| on[j]).unwrap_or(n);
            if i > 0 && j < n && ss[j].s - ss[i - 1].s <= WALL_BRIDGE && (i..j).all(open) {
                on[i..j].iter_mut().for_each(|v| *v = true);
            }
            i = j;
        }
        let mut near = vec![f64::INFINITY; n];
        let mut last = f64::NEG_INFINITY;
        for i in 0..n {
            if on[i] {
                last = ss[i].s;
            }
            near[i] = ss[i].s - last;
        }
        let mut next = f64::INFINITY;
        for i in (0..n).rev() {
            if on[i] {
                next = ss[i].s;
            }
            near[i] = near[i].min(next - ss[i].s);
            out[i][k] = (1.0 - near[i] / WALL_TAPER).clamp(0.0, 1.0) as f32;
        }
    }
    out
}
/// How far past its own ends a bridge group member's deck may reach (to the group's
/// common end lines, skewed against the member) [m].
const GROUP_SKEW: f64 = 12.0;
/// Ribbons overlapping at heights less than this apart share one surface: asphalt wins
/// over a verge, two verges are a paved gore [m].
pub const OVERLAP_DY: f64 = 0.3;
/// Overlapping ribbons' surfaces are blended (`shared_plane`): each weighs in over this
/// width inside its formation edge and this length before its ends [m].
const SHARE_EDGE: f64 = 3.0;
const SHARE_END: f64 = 4.0;
const SHARE_DY: f64 = 0.8;
/// A verge within this of another lane's formation at its height is a paved gore [m].
const GORE_GAP: f64 = 1.0;
const NO_PATCH: u16 = u16::MAX;

/// Whether `paved` holds somewhere on each of the 8 ways from (x, z), looked at every half
/// metre, `n` times. First where the last point asked for had its answer, mostly the triangle
/// beside this one: the way with no paving, and how far off the paving lay the other ways. Only
/// the order of the looks: the answer is the same in any.
fn all_round(x: f64, z: f64, n: usize, paved: impl Fn(f64, f64) -> bool) -> bool {
    thread_local!(static LAST: std::cell::Cell<(usize, [usize; 8])> = const { std::cell::Cell::new((0, [1; 8])) });
    let (first, mut at) = LAST.get();
    let open = (0..8).map(|k| (first + k) % 8).find(|&k| {
        let a = k as f64 * std::f64::consts::FRAC_PI_4;
        let (dx, dz) = (a.cos(), a.sin());
        let there = |j: &usize| {
            let r = 0.5 * *j as f64;
            paved(x + r * dx, z + r * dz)
        };
        let found = Some(at[k]).filter(|j| *j <= n).filter(there).or_else(|| (1..=n).find(there));
        at[k] = found.unwrap_or(at[k]);
        found.is_none()
    });
    LAST.set((open.unwrap_or(first), at));
    open.is_none()
}

/// Paved shoulder outside the edge line, from the asphalt half width.
pub fn shoulder(hw: f64) -> f64 {
    (hw - 3.6).clamp(0.25, 1.5)
}

#[inline]
fn smoothstep(x: f64) -> f64 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Clone, Copy, Debug)]
struct Seg {
    c0: [f64; 2],
    dc: [f64; 2],
    n0: [f64; 2],
    dn: [f64; 2],
    s0: f64,
    len: f64,
    /// Per-quad constants of `invert`: -cross(dc, dn) and cross(dc, n0).
    a: f64,
    k: f64,
}

#[inline]
fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

impl Seg {
    fn new(c0: [f64; 2], dc: [f64; 2], n0: [f64; 2], dn: [f64; 2], s0: f64, len: f64) -> Seg {
        Seg { c0, dc, n0, dn, s0, len, a: -cross(dc, dn), k: cross(dc, n0) }
    }

    /// t of point `p` in this quad's ruled parameterisation (unbounded; d: `d_at`).
    #[inline]
    fn invert_t(&self, p: [f64; 2]) -> f64 {
        let q = [p[0] - self.c0[0], p[1] - self.c0[1]];
        let a = self.a;
        let b = cross(q, self.dn) - self.k;
        let c = cross(q, self.n0);
        let t = if a.abs() < 1e-12 * b.abs().max(1e-300) || a == 0.0 {
            if b.abs() < 1e-300 {
                0.0
            } else {
                -c / b
            }
        } else {
            let disc = b * b - 4.0 * a * c;
            if disc < 0.0 {
                -c / b
            } else {
                let r = disc.sqrt();
                let qq = -0.5 * (b + if b >= 0.0 { r } else { -r });
                let t1 = qq / a;
                let t2 = if qq != 0.0 { c / qq } else { t1 };
                if (t1 - 0.5).abs() <= (t2 - 0.5).abs() {
                    t1
                } else {
                    t2
                }
            }
        };
        t
    }

    #[inline]
    fn d_at(&self, p: [f64; 2], t: f64) -> f64 {
        let r = [p[0] - self.c0[0] - t * self.dc[0], p[1] - self.c0[1] - t * self.dc[1]];
        let n = [self.n0[0] + t * self.dn[0], self.n0[1] + t * self.dn[1]];
        (r[0] * n[0] + r[1] * n[1]) / (n[0] * n[0] + n[1] * n[1])
    }
}

/// Interpolated cross-section parameters.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lateral {
    pub hw: [f64; 2],
    pub verge: f64,
    pub crown: f64,
    pub slope: f64,
    pub median: f64,
    pub flags: u8,
    /// Kerbed pavement widths left / right (0 = none) and the carriageway surface class.
    pub pave: [f64; 2],
    pub surf: u8,
    /// How much of the surface's roughness is a stone street's (its waves and its setts):
    /// 1 on stone, 0 off it, eased over the one segment between a stone sample and one
    /// that is not, so the tyres meet no lip where the paving changes.
    pub stone: f64,
    /// Distance from the centre line at which the embankment has faded out, per side
    /// (less than `BLEND1` past the formation on the inside of tight curves, where the
    /// cross-sections of neighbouring sections would otherwise cross).
    pub lim: [f64; 2],
    /// Held by a retaining wall at the formation edge (beside a tunnel portal's approach),
    /// per side: 1 where the embankment stops there, 0 where it fades as usual (linear
    /// between sections, so the ground stays continuous at the wall's ends).
    pub hold: [f64; 2],
    /// Cut face held by a retaining wall (`flags::WALL_*`), per side: 1 along the wall,
    /// falling to 0 over `WALL_TAPER` m beyond its ends (the cut's slope eases from the
    /// wall's vertical face back to the open cut's: no vertical face of ground running up
    /// the hillside from the wall's end).
    pub wallw: [f64; 2],
}

impl Lateral {
    /// Embankment fade (start, end) in metres past the formation edge on the side of `d`.
    #[inline]
    pub fn fade(&self, d: f64) -> (f64, f64) {
        let room = (self.lim[if d < 0.0 { 0 } else { 1 }] - self.formation(d)).max(2.0);
        let u1 = room.min(BLEND1);
        let w = self.held(d);
        (u1 * BLEND0 / BLEND1 * (1.0 - w), u1 + (HOLD_FADE - u1) * w)
    }
    /// Formation half width (asphalt + verge or kerbed pavement) on the side of `d`.
    #[inline]
    pub fn formation(&self, d: f64) -> f64 {
        let k = if d < 0.0 { 0 } else { 1 };
        self.hw[k] + self.verge.max(self.pave[k])
    }
    /// Kerbed pavement width on the side of `d` (0 = none).
    #[inline]
    pub fn pavement(&self, d: f64) -> f64 {
        self.pave[if d < 0.0 { 0 } else { 1 }]
    }
    #[inline]
    pub fn asphalt(&self, d: f64) -> f64 {
        if d < 0.0 {
            self.hw[0]
        } else {
            self.hw[1]
        }
    }
    /// Height of the cross-section relative to the centre-line height.
    #[inline]
    pub fn offset(&self, d: f64) -> f64 {
        let a = d.abs() - self.asphalt(d);
        let drop = if a <= 0.0 {
            0.0
        } else if self.pavement(d) > 0.0 {
            -KERB_UP * smoothstep(a / KERB_CHAMFER)
        } else {
            VERGE_DROP * smoothstep(a / VERGE_EDGE)
        };
        -self.crown * ((d * d + CROWN_ROUND * CROWN_ROUND).sqrt() - CROWN_ROUND) + self.slope * d - drop
    }
    /// Held by a wall at the formation edge on the side of `d` (`hold`, 0 to 1).
    #[inline]
    pub fn held(&self, d: f64) -> f64 {
        self.hold[if d < 0.0 { 0 } else { 1 }]
    }
    /// Retaining wall on the side of `d`.
    #[inline]
    pub fn wall(&self, d: f64) -> bool {
        self.flags & if d < 0.0 { flags::WALL_LEFT } else { flags::WALL_RIGHT } != 0
    }
}

/// A structure on a ribbon, as the runtime sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    pub s: [f64; 2],
    pub kind: StructKind,
    pub half: [f64; 2],
    pub height: f64,
    /// Index into `Scene::structures`.
    pub index: usize,
}

impl RoadRt {
    /// The first gap (in `gaps` order) with s[0] < s < s[1]: of the gaps starting before
    /// `s` (a prefix, sorted by start), the first whose end is past `s`, which is where the
    /// running maximum of the ends first passes `s`.
    #[inline]
    fn gap_at(&self, s: f64) -> Option<usize> {
        let n = self.gaps.partition_point(|g| g.s[0] < s);
        let k = self.gap_end[..n].partition_point(|&e| e <= s);
        (k < n && s < self.gaps[k].s[1]).then_some(k)
    }

    /// Whether a walk that starts at segment `i` can end on a bridge or in a tunnel.
    #[inline]
    fn gap_near(&self, i: usize) -> bool {
        if self.gaps.is_empty() {
            return false;
        }
        let far = WALK + 45 + self.longest_turn;
        let to = &self.segs[(i + far).min(self.segs.len() - 1)];
        let n = self.gaps.partition_point(|g| g.s[0] < to.s0 + to.len + GROUP_SKEW);
        n > 0 && self.gap_end[n - 1] > self.segs[i.saturating_sub(far)].s0 - GROUP_SKEW
    }
}

/// A walk along a road goes this many segments at most. (Then up to 15 more where it is stuck, and in a
/// tight turn from anywhere to anywhere between 15 before it and 15 past it.)
const WALK: usize = 200;
/// So far along itself a road that turns back is looked for [m].
const TURNS: f64 = 40.0;
/// Where a road's sections cross this close to its paving, a walk along it can already end on the wrong
/// one for a place on the paving [m] (0.4 m past it at the tightest bend it was seen in).
const PAST_PAVING: f64 = 1.0;

/// Where a road turns tighter than it is wide, so that its sections cross on the paving, or a place on
/// it lies on the leg that comes and on the one that goes: the first and last point of each such turn. `at`: a
/// point, its normal to the right and the half width to each side; `ds` from one to the next.
pub(crate) fn turns(n: usize, ds: f64, at: impl Fn(usize) -> ([f64; 2], [f64; 2], [f64; 2])) -> Vec<(usize, usize)> {
    let far = (TURNS / ds) as usize;
    let mut out: Vec<(usize, usize)> = Vec::new();
    for i in 0..n {
        let (p, nr, hw) = at(i);
        for (k, sign) in [(0, -1.0), (1, 1.0)] {
            let edge = [0, 1].map(|d| p[d] + sign * hw[k] * nr[d]);
            let on = |j: &usize| {
                let (q, _, w) = at(*j);
                (q[0] - edge[0]).hypot(q[1] - edge[1]) < w[k].min(hw[k]) - 0.05
            };
            let crossed = || {
                let (q, m, w) = (i + 1 < n).then(|| at(i + 1))?;
                let v = [0, 1].map(|d| q[d] - p[d]);
                let e = [0, 1].map(|d| q[d] + sign * w[k] * m[d] - edge[d]);
                (e[0] * v[0] + e[1] * v[1] < 0.0).then_some(i + 1)
            };
            let Some(j) = (i + 1..n.min(i + far)).rev().find(on).or_else(crossed) else { continue };
            match out.last_mut() {
                Some(l) if i <= l.1 + 1 => l.1 = l.1.max(j),
                _ => out.push((i, j)),
            }
        }
    }
    out
}

struct RoadRt {
    samples: Vec<RoadSample>,
    segs: Vec<Seg>,
    /// Its `turns`, by the paving and `PAST_PAVING`.
    turns: Vec<(usize, usize)>,
    /// The most segments one of them has.
    longest_turn: usize,
    /// Per section: `Lateral::lim`.
    lim: Vec<[f64; 2]>,
    /// Per section: held by a wall at the formation edge, per side (`Lateral::hold`).
    hold: Vec<[bool; 2]>,
    /// Per section: `Lateral::wallw`.
    wallw: Vec<[f32; 2]>,
    /// Bridges and tunnels (culverts do not cut the formation), sorted by station.
    gaps: Vec<Gap>,
    /// Per gap: the largest end station of it and the gaps before it.
    gap_end: Vec<f64>,
    /// Largest formation half width plus the blend distance.
    reach: f64,
    /// A street of a drivable area (`RoadKind::Street`).
    street: bool,
    /// Its length from its first station to its last [m] (a world tile's piece: its whole
    /// road's, `format::RoadPiece`).
    len: f64,
    /// Per gap: for a member of a bridge group, the group deck's frame and end lines
    /// (origin, unit axis, first and last end line along it): a point is on the deck
    /// between the two common end lines, whatever station its projection has (a member's
    /// own end, square to it, is skewed against them).
    group_ends: Vec<Option<([f64; 2], [f64; 2], f64, f64)>>,
    /// The gaps with `group_ends` set, ascending (what a lookup outside every gap scans).
    grouped: Vec<u32>,
}

/// A point located on a road: segment, quad parameter, distance along, lateral offset,
/// distance beyond the road's end (0 unless past the first / last section or into a
/// bridge or tunnel; then `s` is that end), the cross-section there, and the structure
/// the raw station falls in (`gap`, with `raw` = (segment, t, station) unclamped).
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub road: usize,
    pub seg: usize,
    pub t: f64,
    pub s: f64,
    pub d: f64,
    pub beyond: f64,
    pub lat: Lateral,
    pub gap: u16,
    pub raw: (usize, f64, f64),
}

impl PartialEq for Hit {
    fn eq(&self, o: &Hit) -> bool {
        self.road == o.road && self.seg == o.seg && self.t == o.t && self.d == o.d && self.beyond == o.beyond
    }
}

/// A ribbon's edge-line pieces in its junction sections (`SceneTerrain::edge_paint`).
#[derive(Default)]
struct EdgePaint {
    /// Station where each piece starts (outside junction sections: one piece per section).
    start: Vec<f64>,
    /// Per side (left, right): whether the piece is painted.
    shown: [Vec<bool>; 2],
}

/// What the ground is at a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Surface {
    Asphalt,
    Paint,
    Verge,
    /// Kerb or top of a raised island.
    Island,
    /// Stone setts / paving stones (a street's carriageway).
    Stone,
    /// Top of a kerbed pavement.
    Pavement,
    Ground(Cover),
}

impl Surface {
    /// The soil of this surface when it gives way under a tyre, wet or dry; `None` for
    /// ground taken as rigid. Beach sand is sand; scrub, woodland and orchards stand on a
    /// sandy loam; wetland on clay, deep mud when wet. Dry grass (meadows, bare earth,
    /// tracks: the bake's default land) is firm ground with its friction scale: car tyres
    /// on dry grass over hard ground slide at 0.36-0.38 of their load in published
    /// locked-wheel tests (see `Cover::mu`) and sink by millimetres, so it behaves as
    /// rubber on a firm surface with a peak and a lower sliding value, not as a tilled soil
    /// sheared to failure (on that loam the grip at a driver's slips came out at
    /// 0.13-0.37 of the load, snow's level). Wet grass is soaked ground and takes the wet
    /// loam, as before (a choice: the published wet values, 0.21-0.24, are for water
    /// sprayed on hard ground, not for a soaked field). Scrub, woodland and orchards stay
    /// on the loam (a choice, flagged: tilled orchard earth and the litter under scrub
    /// and trees are taken as soft; no car figure was found for them). Gravel and shingle
    /// (river beds, gravel roads), railway ballast, verges, rock and every paved surface
    /// are rigid with their friction scale: no Bekker values are tabled for coarse
    /// gravel, and a bed of crushed stone or shingle carries a car tyre's 150-250 kPa
    /// with a sinkage of millimetres, so its effect on a car is its friction (a
    /// choice, flagged). The open sea is left rigid as before.
    pub fn soil_of(self, m: Moisture) -> Option<SoilKind> {
        let wet = m == Moisture::Wet;
        match self {
            Surface::Ground(Cover::Sand) => Some(if wet { SoilKind::WetSand } else { SoilKind::DrySand }),
            Surface::Ground(Cover::Grass) => wet.then_some(SoilKind::WetLoam),
            Surface::Ground(Cover::Scrub | Cover::Trees | Cover::Orchard) => Some(if wet { SoilKind::WetLoam } else { SoilKind::SandyLoam }),
            Surface::Ground(Cover::Wetland) => Some(if wet { SoilKind::Mud } else { SoilKind::Clay }),
            _ => None,
        }
    }

    /// What a tyre meets on this surface, wet or dry: its friction and its soil.
    pub fn ground(self, m: Moisture) -> Ground {
        match self.soil_of(m) {
            Some(k) => Ground::loose(self.mu(), k.soil()),
            None => Ground::rigid(self.mu()),
        }
    }

    pub fn mu(self) -> f64 {
        match self {
            Surface::Asphalt => 1.0,
            Surface::Paint => PAINT_MU,
            Surface::Verge => VERGE_MU,
            Surface::Island => 0.5,
            Surface::Stone => STONE_MU,
            Surface::Pavement => PAVEMENT_MU,
            Surface::Ground(c) => c.mu(),
        }
    }
}

struct IslandRt {
    pts: Vec<[f64; 2]>,
    bb: [f64; 4],
    kerb: f64,
    /// Lookup grid for `inset` on long outlines, built at the first query.
    grid: std::sync::OnceLock<IslandGrid>,
}

/// Per-cell candidate edges of an island outline, so `inset` does not walk every edge.
/// The answer is the same to the bit: `near` holds every edge that can be the nearest to
/// any point of the cell (min is exact and order-free), `rows` every edge whose z range
/// meets the row (the only ones the crossing count can see).
struct IslandGrid {
    nx: usize,
    nz: usize,
    cell: [f64; 2],
    near: Vec<Vec<u32>>,
    rows: Vec<Vec<u32>>,
    /// Per cell: every point of it is more than `KERB_EDGE` from the outline (the
    /// distance from the cell's centre less its half diagonal, with a margin far above
    /// rounding), so the kerb there is whole or none and only the crossing count matters
    /// (`IslandRt::kerb_inset`).
    far: Vec<bool>,
}

/// Outlines up to this many edges are walked directly.
const ISLAND_GRID_FROM: usize = 24;

impl IslandRt {
    #[inline]
    fn edge_dist(&self, i: usize, x: f64, z: f64) -> f64 {
        let n = self.pts.len();
        let a = self.pts[i];
        let b = self.pts[(i + 1) % n];
        let d = [b[0] - a[0], b[1] - a[1]];
        let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
        let t = (((x - a[0]) * d[0] + (z - a[1]) * d[1]) / l2).clamp(0.0, 1.0);
        (x - a[0] - t * d[0]).hypot(z - a[1] - t * d[1])
    }

    #[inline]
    fn crosses(&self, i: usize, x: f64, z: f64) -> bool {
        let n = self.pts.len();
        let a = self.pts[i];
        let b = self.pts[(i + 1) % n];
        (a[1] > z) != (b[1] > z) && x < a[0] + (z - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
    }

    fn build_grid(&self) -> IslandGrid {
        let n = self.pts.len();
        let (w, h) = (self.bb[1] - self.bb[0], self.bb[3] - self.bb[2]);
        let nx = ((w / 1.5).ceil() as usize).clamp(1, 96);
        let nz = ((h / 1.5).ceil() as usize).clamp(1, 96);
        let cell = [(w / nx as f64).max(1e-9), (h / nz as f64).max(1e-9)];
        // (a point of the cell is at most `r` from its centre; rounding margin on top)
        let r = 0.5 * cell[0].hypot(cell[1]);
        let mut near = Vec::with_capacity(nx * nz);
        let mut far = Vec::with_capacity(nx * nz);
        let mut ds = vec![0.0; n];
        for k in 0..nz {
            for j in 0..nx {
                let c = [self.bb[0] + (j as f64 + 0.5) * cell[0], self.bb[2] + (k as f64 + 0.5) * cell[1]];
                let mut dmin = f64::INFINITY;
                for (i, d) in ds.iter_mut().enumerate() {
                    *d = self.edge_dist(i, c[0], c[1]);
                    dmin = dmin.min(*d);
                }
                let lim = dmin + 2.0 * r + 1e-6;
                near.push((0..n).filter(|&i| ds[i] <= lim).map(|i| i as u32).collect());
                far.push(dmin - r > KERB_EDGE + 1e-6);
            }
        }
        let mut rows = vec![Vec::new(); nz];
        for i in 0..n {
            let (za, zb) = (self.pts[i][1], self.pts[(i + 1) % n][1]);
            let k0 = (((za.min(zb) - self.bb[2]) / cell[1]).floor() - 1.0).max(0.0) as usize;
            let k1 = ((((za.max(zb) - self.bb[2]) / cell[1]).floor() + 1.0).max(0.0) as usize).min(nz - 1);
            for row in rows.iter_mut().take(k1 + 1).skip(k0.min(nz - 1)) {
                row.push(i as u32);
            }
        }
        IslandGrid { nx, nz, cell, near, rows, far }
    }

    /// Inward distance from the outline (negative outside), or None outside the bbox.
    #[inline]
    fn inset(&self, x: f64, z: f64) -> Option<f64> {
        if x < self.bb[0] || x > self.bb[1] || z < self.bb[2] || z > self.bb[3] {
            return None;
        }
        let n = self.pts.len();
        let mut inside = false;
        let mut best = f64::INFINITY;
        if n < ISLAND_GRID_FROM {
            for i in 0..n {
                if self.crosses(i, x, z) {
                    inside = !inside;
                }
                best = best.min(self.edge_dist(i, x, z));
            }
        } else {
            let g = self.grid.get_or_init(|| self.build_grid());
            let j = (((x - self.bb[0]) / g.cell[0]) as usize).min(g.nx - 1);
            let k = (((z - self.bb[2]) / g.cell[1]) as usize).min(g.nz - 1);
            for &i in &g.rows[k] {
                if self.crosses(i as usize, x, z) {
                    inside = !inside;
                }
            }
            for &i in &g.near[k * g.nx + j] {
                best = best.min(self.edge_dist(i as usize, x, z));
            }
        }
        Some(if inside { best } else { -best })
    }

    /// `inset` as the kerb reads it (`SceneTerrain::island_kerb`, the surface's island
    /// test): the same, except in a cell of the grid wholly more than `KERB_EDGE` from the
    /// outline, where it is `KERB_EDGE` inside and `-KERB_EDGE` outside without measuring
    /// the edges. The kerb's rise is the same to the bit: `smoothstep(u / KERB_EDGE)` is
    /// exactly 1 for every u at or beyond `KERB_EDGE` (clamped to 1, then 1 * 1 * (3 - 2)),
    /// and only the sign of u decides the rest. In the old town's patch the edges measured
    /// beside the pavements were most of a physics tick.
    #[inline]
    fn kerb_inset(&self, x: f64, z: f64) -> Option<f64> {
        if x < self.bb[0] || x > self.bb[1] || z < self.bb[2] || z > self.bb[3] {
            return None;
        }
        if self.pts.len() < ISLAND_GRID_FROM {
            return self.inset(x, z);
        }
        let g = self.grid.get_or_init(|| self.build_grid());
        let j = (((x - self.bb[0]) / g.cell[0]) as usize).min(g.nx - 1);
        let k = (((z - self.bb[2]) / g.cell[1]) as usize).min(g.nz - 1);
        if !g.far[k * g.nx + j] {
            return self.inset(x, z);
        }
        let mut inside = false;
        for &i in &g.rows[k] {
            if self.crosses(i as usize, x, z) {
                inside = !inside;
            }
        }
        Some(if inside { KERB_EDGE } else { -KERB_EDGE })
    }

    /// `inset` by walking every edge (the reference the grid is tested against).
    #[cfg(test)]
    fn inset_plain(&self, x: f64, z: f64) -> Option<f64> {
        if x < self.bb[0] || x > self.bb[1] || z < self.bb[2] || z > self.bb[3] {
            return None;
        }
        let (mut inside, mut best) = (false, f64::INFINITY);
        for i in 0..self.pts.len() {
            if self.crosses(i, x, z) {
                inside = !inside;
            }
            best = best.min(self.edge_dist(i, x, z));
        }
        Some(if inside { best } else { -best })
    }
}

#[cfg(test)]
mod water_shore_tests {
    use super::*;

    /// Each cell takes the highest water within `WATER_SHORE` of it, none beyond.
    #[test]
    fn levels_spread_to_the_shore() {
        let (nx, nz) = (20, 12);
        let mut h = vec![0f32; nx * nz];
        h[5 * nx + 3] = 1.0;
        h[5 * nx + 12] = 2.0;
        let cells = crate::lattice::Dense { x0: 0.0, z0: 0.0, cell: 60.0, nx, nz, h };
        let waters = [crate::format::Water { name: "low".into(), level: 65.0 }, crate::format::Water { name: "high".into(), level: 570.0 }];
        let s = water_shore(&cells, &waters);
        let r = (WATER_SHORE / 60.0).round() as usize;
        assert_eq!(s[5 * nx + 3], 65.0);
        assert_eq!(s[(5 - r) * nx + 3 - r.min(3)], 65.0);
        assert!(s[(5 + r + 1) * nx + 3].is_nan());
        // Between the two, within reach of both: the higher one.
        assert_eq!(s[5 * nx + 8], 570.0);
        assert_eq!(s[5 * nx + 12 + r], 570.0);
        assert!(s[5 * nx + 12 + r + 1].is_nan());
        assert!(water_shore(&crate::lattice::Dense::default(), &waters).is_empty());
    }
}

#[cfg(test)]
mod island_grid_tests {
    use super::*;

    /// A baked scene from `M7_SCENES` (or the checkout's `assets/scenes`), if there.
    fn baked(name: &str) -> Option<SceneTerrain> {
        let dir = std::env::var_os("M7_SCENES")
            .filter(|v| !v.is_empty())
            .map_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenes"), std::path::PathBuf::from);
        let path = dir.join(format!("{name}.m7scene"));
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("*** SKIPPED: {} not found, nothing checked ***", path.display());
            return None;
        };
        Some(SceneTerrain::new(&crate::format::Scene::from_bytes(&bytes).expect("read scene")))
    }

    /// The kerb and the surface's island test as they were: every island of the patch,
    /// each by `inset`.
    fn kerb_by_walk(t: &SceneTerrain, pi: usize, x: f64, z: f64) -> (f64, bool) {
        let (mut h, mut on) = (0.0, false);
        for &ii in &t.patches[pi].island_index.all {
            let isl = &t.islands[ii as usize];
            if isl.kerb > 0.0 {
                if let Some(u) = isl.inset(x, z) {
                    if u > 0.0 {
                        h += isl.kerb * smoothstep(u / KERB_EDGE);
                        on = true;
                    }
                }
            }
        }
        (h, on)
    }

    /// The per-patch island index and the kerb's inset give the kerb and the island test
    /// to the bit of a walk of every island by `inset`, on both baked scenes: over every
    /// patch with islands on a 0.37 m lattice running 6 m past its rectangle, and across
    /// every island edge at offsets around the kerb's width.
    #[test]
    fn island_kerbs_match_the_walk_of_every_island() {
        for name in ["tusa-cefalu", "busa"] {
            let Some(t) = baked(name) else { continue };
            let (mut n, mut raised) = (0usize, 0usize);
            let mut check = |pi: usize, x: f64, z: f64| {
                let (h, on) = kerb_by_walk(&t, pi, x, z);
                assert_eq!(t.island_kerb(pi, x, z).to_bits(), h.to_bits(), "{name} patch {pi} at {x},{z}");
                assert_eq!(t.on_raised_island(pi, x, z), on, "{name} patch {pi} at {x},{z}");
                n += 1;
                raised += on as usize;
            };
            for (pi, pr) in t.patches.iter().enumerate() {
                if pr.island_index.all.is_empty() {
                    continue;
                }
                let p = &pr.p;
                let (x1, z1) = (p.x0 + p.cell * (p.nx - 1) as f64, p.z0 + p.cell * (p.nz - 1) as f64);
                let mut z = p.z0 - 6.0;
                while z <= z1 + 6.0 {
                    let mut x = p.x0 - 6.0;
                    while x <= x1 + 6.0 {
                        check(pi, x, z);
                        x += 0.37;
                    }
                    z += 0.37;
                }
                for &ii in &pr.island_index.all {
                    let isl = &t.islands[ii as usize];
                    let m = isl.pts.len();
                    for i in 0..m {
                        let (a, b) = (isl.pts[i], isl.pts[(i + 1) % m]);
                        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
                        let l = dx.hypot(dz).max(1e-9);
                        let nrm = [-dz / l, dx / l];
                        for f in [0.1, 0.37, 0.5, 0.83] {
                            for o in [-1.0, -0.05, -0.031, -0.03, -0.029, -0.001, 0.0, 0.001, 0.029, 0.03, 0.031, 0.05, 1.0] {
                                check(pi, a[0] + f * dx + o * nrm[0], a[1] + f * dz + o * nrm[1]);
                            }
                        }
                    }
                }
            }
            eprintln!("{name}: {n} points compared, {raised} on a raised island");
            assert!(raised > 0, "{name}: no point on an island: nothing compared");
        }
    }

    /// The islands tested and the edges measured by one kerb lookup at (x, z) (what
    /// `island_kerb` does there).
    fn kerb_cost(t: &SceneTerrain, pi: usize, x: f64, z: f64) -> (usize, usize) {
        let mut edges = 0;
        let near = t.patches[pi].island_index.query(x, z);
        for &ii in near {
            let isl = &t.islands[ii as usize];
            if x < isl.bb[0] || x > isl.bb[1] || z < isl.bb[2] || z > isl.bb[3] {
                continue;
            }
            if isl.pts.len() < ISLAND_GRID_FROM {
                edges += isl.pts.len();
                continue;
            }
            let g = isl.grid.get_or_init(|| isl.build_grid());
            let j = (((x - isl.bb[0]) / g.cell[0]) as usize).min(g.nx - 1);
            let k = (((z - isl.bb[2]) / g.cell[1]) as usize).min(g.nz - 1);
            if !g.far[k * g.nx + j] {
                edges += g.near[k * g.nx + j].len();
            }
        }
        (near.len(), edges)
    }

    /// The kerb lookups' cost in Cefalù's old town, by count: islands tested and island
    /// edges measured per lookup, on a 0.25 m lattice over 120 m by 120 m around the
    /// spot the old town's frame-rate bench starts from. Before the patch's island index
    /// and the kerb's inset (2026-12-19) every lookup there tested all 36 islands of the
    /// old town's patch, and the bench's drive measured about 10 edges per island it
    /// stood in the box of; a physics tick makes about 1 600 lookups.
    #[test]
    fn old_town_kerb_lookups_stay_cheap() {
        let Some(t) = baked("tusa-cefalu") else { return };
        let (cx, cz) = (-10236.5, -2161.0);
        let Some(c) = t.cell(cx, cz) else {
            eprintln!("*** SKIPPED: no ground index at the old town's bench spot in this bake ***");
            return;
        };
        let Some(pi) = t.patch_at(c, cx, cz) else {
            eprintln!("*** SKIPPED: the old town's bench spot is in no patch in this bake ***");
            return;
        };
        let (mut n, mut tested, mut edges, mut worst) = (0usize, 0usize, 0usize, 0usize);
        let mut z = cz - 60.0;
        while z <= cz + 60.0 {
            let mut x = cx - 60.0;
            while x <= cx + 60.0 {
                let (a, b) = kerb_cost(&t, pi, x, z);
                n += 1;
                tested += a;
                edges += b;
                worst = worst.max(a);
                x += 0.25;
            }
            z += 0.25;
        }
        let (tested, edges) = (tested as f64 / n as f64, edges as f64 / n as f64);
        eprintln!(
            "old town kerb lookups: {} islands in the patch; per lookup {tested:.2} islands tested (worst {worst}), {edges:.2} edges measured",
            t.patches[pi].island_index.all.len()
        );
        assert!(tested <= 4.0 && worst <= 12, "{tested:.2} islands tested per lookup (worst {worst})");
        assert!(edges <= 2.0, "{edges:.2} edges measured per lookup");
    }

    /// The grid gives the same bits as walking every edge, on a wavy 400-edge outline.
    #[test]
    fn grid_matches_plain_walk() {
        let n = 400;
        let pts: Vec<[f64; 2]> = (0..n)
            .map(|i| {
                let a = i as f64 / n as f64 * std::f64::consts::TAU;
                let r = 40.0 + 9.0 * (7.0 * a).sin() + 3.0 * (23.0 * a).cos();
                [100.0 + 2.2 * r * a.cos(), 50.0 + 0.6 * r * a.sin()]
            })
            .collect();
        let isl = island_rt(&Island { pts, kerb: 0.12 });
        let mut seed = 12345u64;
        let mut rnd = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        for _ in 0..200_000 {
            let x = isl.bb[0] + rnd() * (isl.bb[1] - isl.bb[0]);
            let z = isl.bb[2] + rnd() * (isl.bb[3] - isl.bb[2]);
            assert_eq!(isl.inset(x, z).map(f64::to_bits), isl.inset_plain(x, z).map(f64::to_bits), "at {x},{z}");
        }
    }

    /// `IslandOutline::inset` in the margin outside the box: minus the nearest edge's
    /// distance; beyond the margin, nothing.
    #[test]
    fn outline_margin_outside_the_box() {
        let sq = Island { pts: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]], kerb: 0.12 };
        let o = IslandOutline::new(&sq);
        assert_eq!(o.inset(-0.5, 5.0, 1.0), Some(-0.5));
        assert_eq!(o.inset(-1.5, 5.0, 1.0), None);
        assert_eq!(o.inset(-0.5, 5.0, 0.0), None);
        assert_eq!(o.inset(2.0, 5.0, 1.0), Some(2.0));
    }
}

/// A raster cell's setts (`PatchRt::lay`), 0 until it is looked at. The low four bits:
/// which of its corners (x0 z0, x1 z0, x0 z1, x1 z1) are stone with no other paving at
/// the nodes next to them (the setts are felt in full there and fade over the cell
/// towards a corner that is not). Above them, whose setts lie on the cell: none; a
/// square's; not the same at its corners and its middle; from `LAY_ROAD` on, that street's.
const LAY_UNKNOWN: u16 = 0;
const LAY_NONE: u16 = 1;
const LAY_SQUARE: u16 = 2;
const LAY_MIXED: u16 = 3;
const LAY_ROAD: u16 = 4;

struct PatchRt {
    p: std::sync::Arc<Patch>,
    /// The islands reaching into the patch's rectangle, by cell (`IslandIndex::all`: all
    /// of them).
    island_index: IslandIndex,
    /// The squares paved in setts reaching into the patch (`paint::SETTS`): outline and
    /// bounding box.
    setts: Vec<(Vec<[f64; 2]>, [f64; 4])>,
    /// Whether stone may lie on the patch: a square paved in setts reaches into it or a
    /// stone street comes within its rectangle (the heights look for the setts only then).
    stone: bool,
    /// Whose setts lie on each cell of the patch's raster (`LAY_*`; `SceneTerrain::
    /// lay_cell`), worked out when a cell is first asked for: the same value whoever
    /// writes it. Empty when no stone may lie on the patch.
    lay: Vec<AtomicU16>,
    /// A street's setts under each cell of the raster, for the tyres (`SceneTerrain::
    /// cell_felt`): made when the patch's core is first driven on.
    place: std::sync::OnceLock<Box<[PlaceCell]>>,
    /// The retaining walls through the patch (`CutWall`).
    cuts: Vec<CutWall>,
    /// Broad phase over the cut walls' segments.
    cut_grid: CutGrid,
}

/// A point's place on a street's setts over one cell of a patch's raster, as the tyres
/// read it in the patch's core (`SceneTerrain::cell_felt`).
struct PlaceCell {
    /// `PLACE_UNKNOWN`, `PLACE_EXACT`, `PLACE_FITTED` or `PLACE_WALKED`.
    state: AtomicU8,
    /// The place at the cell's corners, its edges' middles and its middle (3 by 3, x then
    /// z), across then along, in the felt tile's samples (`setts::FELT_PER_M`) less whole
    /// tiles: `f32` bits. The place inside is the second-degree surface through them (a
    /// street bends within a cell: the plane through its corners is up to 3 mm off).
    /// On a `PLACE_WALKED` cell the first entry is the number of the street's section
    /// under the cell's middle instead, and the rest is unused.
    at: [AtomicU32; 18],
}
const PLACE_UNKNOWN: u8 = 0;
/// The street is located at every point (the street's edge or end in the cell, a kink).
const PLACE_EXACT: u8 = 1;
/// The whole cell lies in one of the street's sections (its corners do, and a section's
/// lines are straight), where the place is smooth, and the surface through the nine
/// places is within `PLACE_TOL` of the street's own at the eight points between.
const PLACE_FITTED: u8 = 2;
/// The street's own place, worked out from its section alone (`SceneTerrain::walk_place`,
/// from the section in `PlaceCell::at[0]`): a cell one of the street's sections' lines
/// crosses, where the place has a kink no such surface follows.
const PLACE_WALKED: u8 = 3;
/// A cell's place is taken from the surface through its nine places where that lies
/// within this of the street's own, across and along, at eight points between them [m].
/// A choice: 0.1 mm of place is 0.06 mm of height where the setts' felt surface is
/// steepest (less than 0.3 each way and both at once, `setts::tests`, the steepest 5 mm
/// step), a hundredth of the relief. Between the checked points the surface may be
/// further off; `place_cell_tests` compares every such cell of the scene's junctions on
/// a grid of 9 by 9, corners and edges included, and holds the height to 0.06 mm.
const PLACE_TOL: f64 = 1e-4;
/// Such a cell lies this far inside the street's formation at each of those points [m].
/// Assumed: a margin of a centimetre, far over the rounding of a location, so that no
/// point of the cell falls on the formation's edge, where the street's place ends.
const PLACE_INSIDE: f64 = 0.01;
/// The second-degree weights of the places at 0, 1/2 and 1 for a point at `u` between.
#[inline]
fn fit3(u: f64) -> [f64; 3] {
    [(2.0 * u - 1.0) * (u - 1.0), 4.0 * u * (1.0 - u), u * (2.0 * u - 1.0)]
}

/// A patch's islands by `CELL` m cell of the patch's rectangle: each cell lists every
/// island of the patch whose bounding box meets it, in the patch's order, so the kerb and
/// surface lookups visit the same islands in the same order as a walk of them all would,
/// less the ones whose box does not hold the point (`IslandRt::inset` is None there, and
/// they add nothing). Outside the rectangle (a kerb across a patch's border) every island.
/// (The old town's patch holds 36 islands: the walk of them all at every ground query
/// was most of a physics tick there.)
struct IslandIndex {
    x0: f64,
    z0: f64,
    nx: usize,
    nz: usize,
    start: Vec<u32>,
    items: Vec<u32>,
    /// Every island of the patch, in order.
    all: Vec<u32>,
}

impl IslandIndex {
    const CELL: f64 = 16.0;

    fn build(x0: f64, z0: f64, x1: f64, z1: f64, isl: &[usize], islands: &[IslandRt]) -> IslandIndex {
        let c = Self::CELL;
        let nx = (((x1 - x0) / c).floor() as usize + 1).max(1);
        let nz = (((z1 - z0) / c).floor() as usize + 1).max(1);
        let mut cells: Vec<Vec<u32>> = vec![Vec::new(); nx * nz];
        // (the cell of a point is `query`'s: the same expression, and floor / division
        // are monotone, so a box holding the point meets the point's cell)
        let ix = |x: f64| (((x - x0) / c).floor().max(0.0) as usize).min(nx - 1);
        let iz = |z: f64| (((z - z0) / c).floor().max(0.0) as usize).min(nz - 1);
        for &ii in isl {
            let b = islands[ii].bb;
            if b[1] < x0 || b[0] > x1 || b[3] < z0 || b[2] > z1 {
                continue;
            }
            for k in iz(b[2])..=iz(b[3]) {
                for i in ix(b[0])..=ix(b[1]) {
                    cells[k * nx + i].push(ii as u32);
                }
            }
        }
        let mut start = Vec::with_capacity(nx * nz + 1);
        let mut items = Vec::new();
        for cell in cells {
            start.push(items.len() as u32);
            items.extend(cell);
        }
        start.push(items.len() as u32);
        let all = isl.iter().map(|&i| i as u32).collect();
        IslandIndex { x0, z0, nx, nz, start, items, all }
    }

    /// The islands whose box may hold (x, z), in the patch's order.
    #[inline]
    fn query(&self, x: f64, z: f64) -> &[u32] {
        let fx = (x - self.x0) / Self::CELL;
        let fz = (z - self.z0) / Self::CELL;
        if !(fx >= 0.0 && fz >= 0.0 && fx < self.nx as f64 && fz < self.nz as f64) {
            return &self.all;
        }
        let c = fz as usize * self.nx + fx as usize;
        &self.items[self.start[c] as usize..self.start[c + 1] as usize]
    }
}

/// The segments of a patch's cut walls by `CELL` m cell of the patch's rectangle: each cell
/// lists (wall, segment) of every segment whose grown box (`CutWall::seg_bb`) overlaps it,
/// in wall and segment order, so `SceneTerrain::wall_cut` visits the same segments in the
/// same order as a scan of them all would, less the ones it would skip by their box. (A
/// long wall through a patch has a hundred segments or more, and the scan of them all at
/// every height query was most of a physics tick in Via Messina.)
struct CutGrid {
    x0: f64,
    z0: f64,
    nx: usize,
    nz: usize,
    start: Vec<u32>,
    items: Vec<(u32, u32)>,
}

impl CutGrid {
    const CELL: f64 = 4.0;

    fn build(x0: f64, z0: f64, x1: f64, z1: f64, cuts: &[CutWall]) -> CutGrid {
        let c = Self::CELL;
        let nx = (((x1 - x0) / c).floor() as usize + 1).max(1);
        let nz = (((z1 - z0) / c).floor() as usize + 1).max(1);
        let mut cells: Vec<Vec<(u32, u32)>> = vec![Vec::new(); nx * nz];
        for (wi, cw) in cuts.iter().enumerate() {
            for (si, b) in cw.seg_bb.iter().enumerate() {
                if b[1] < x0 || b[0] > x1 || b[3] < z0 || b[2] > z1 {
                    continue;
                }
                let ix = |x: f64| (((x - x0) / c).floor().max(0.0) as usize).min(nx - 1);
                let iz = |z: f64| (((z - z0) / c).floor().max(0.0) as usize).min(nz - 1);
                for k in iz(b[2])..=iz(b[3]) {
                    for i in ix(b[0])..=ix(b[1]) {
                        cells[k * nx + i].push((wi as u32, si as u32));
                    }
                }
            }
        }
        let mut start = Vec::with_capacity(nx * nz + 1);
        let mut items = Vec::new();
        for cell in cells {
            start.push(items.len() as u32);
            items.extend(cell);
        }
        start.push(items.len() as u32);
        CutGrid { x0, z0, nx, nz, start, items }
    }

    /// The (wall, segment) pairs whose grown box may hold (x, z), or `None` outside the
    /// grid (then every segment).
    #[inline]
    fn query(&self, x: f64, z: f64) -> Option<&[(u32, u32)]> {
        let fx = (x - self.x0) / Self::CELL;
        let fz = (z - self.z0) / Self::CELL;
        if !(fx >= 0.0 && fz >= 0.0 && fx < self.nx as f64 && fz < self.nz as f64) {
            return None;
        }
        let c = fz as usize * self.nx + fx as usize;
        Some(&self.items[self.start[c] as usize..self.start[c + 1] as usize])
    }
}

/// Within this distance of a retaining wall's line through a junction patch the patch's
/// surface is its own side's, read this far out from the line (`SceneTerrain::wall_cut`)
/// [m]: the patch's 0.5 m raster, smoothed between the two streets' levels, ramps across
/// the wall's line by up to a metre either side, its cells straddling the line rose in
/// front of the wall's lower face as jagged shards (to 2.2 m at the dead end of the
/// service street by Via Medici).
pub const WALL_CUT: f64 = 1.0;
/// A wall's cut fades in over this distance from its ends [m] (the surface stays
/// continuous past them, where the two levels meet).
const WALL_CUT_END: f64 = 0.5;

/// A retaining wall (`wall::holds_ground`) through a junction patch: its line, the
/// distance along it at each point, its bounding box grown by `WALL_CUT`.
struct CutWall {
    pts: Vec<[f64; 2]>,
    cum: Vec<f64>,
    bb: [f64; 4],
    /// Each segment's bounding box grown by `WALL_CUT` (and 1 um; a point outside it is farther than
    /// `WALL_CUT` from the segment: skipped before the distance is taken).
    seg_bb: Vec<[f64; 4]>,
    /// Whether each end is free (no other such wall's end within 0.5 m: walls in one line
    /// end to end are cut as one, no fade where they meet).
    free: [bool; 2],
}

/// Where a point lies by a patch's cut walls: the nearest point of the nearest wall's line,
/// the unit vector from it out to the point (the side), the distance, the weight of the
/// cut there (0 to 1: faded in from the wall's ends) and the segment's unit normal.
#[derive(Clone, Copy, Debug)]
pub struct WallCut {
    pub at: [f64; 2],
    pub out: [f64; 2],
    pub d: f64,
    pub w: f64,
    pub n: [f64; 2],
}

/// A zebra crossing (`paint::ZEBRA`) as the surface query sees it: bars of `bar` every
/// `per` metres along the unit axis `u` from `a` (length `len`), `half` deep either side.
struct ZebraRt {
    a: [f64; 2],
    u: [f64; 2],
    len: f64,
    half: f64,
    bar: f64,
    per: f64,
    bb: [f64; 4],
}

impl ZebraRt {
    fn new(p: &crate::format::Paint) -> Option<ZebraRt> {
        if p.kind != crate::format::paint::ZEBRA || p.pts.len() < 2 {
            return None;
        }
        let (a, b) = (p.pts[0], p.pts[p.pts.len() - 1]);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        if len < 1e-6 {
            return None;
        }
        let half = 0.5 * p.width;
        let e = half + 0.1;
        Some(ZebraRt {
            a,
            u: [(b[0] - a[0]) / len, (b[1] - a[1]) / len],
            len,
            half,
            bar: p.dash[0],
            per: p.dash[1].max(p.dash[0]).max(1e-3),
            bb: [a[0].min(b[0]) - e, a[0].max(b[0]) + e, a[1].min(b[1]) - e, a[1].max(b[1]) + e],
        })
    }

    #[inline]
    fn on_bar(&self, x: f64, z: f64) -> bool {
        if x < self.bb[0] || x > self.bb[1] || z < self.bb[2] || z > self.bb[3] {
            return false;
        }
        let q = [x - self.a[0], z - self.a[1]];
        let along = q[0] * self.u[0] + q[1] * self.u[1];
        let across = q[1] * self.u[0] - q[0] * self.u[1];
        along >= 0.0 && along <= self.len && across.abs() <= self.half && along.rem_euclid(self.per) < self.bar
    }
}

/// How far from a lake or reservoir its level still counts as the water nearby
/// (`SceneTerrain::water_near`) [m].
pub const WATER_SHORE: f64 = 240.0;

/// Per water cell the level of the highest water body within `WATER_SHORE` (NaN = none):
/// the levels spread over the cells around them, rows then columns (a square reach).
fn water_shore(cells: &crate::lattice::Dense, waters: &[crate::format::Water]) -> Vec<f32> {
    if cells.is_empty() {
        return Vec::new();
    }
    let (nx, nz) = (cells.nx, cells.nz);
    let r = (WATER_SHORE / cells.cell).round() as usize;
    let level = |id: f32| if id == 0.0 { f32::NAN } else { waters[id as usize - 1].level as f32 };
    let mut a: Vec<f32> = cells.h.iter().map(|&id| level(id)).collect();
    let mut b = vec![f32::NAN; nx * nz];
    for k in 0..nz {
        for i in 0..nx {
            b[k * nx + i] = (i.saturating_sub(r)..=(i + r).min(nx - 1)).map(|j| a[k * nx + j]).fold(f32::NAN, f32::max);
        }
    }
    for k in 0..nz {
        for i in 0..nx {
            a[k * nx + i] = (k.saturating_sub(r)..=(k + r).min(nz - 1)).map(|j| b[j * nx + i]).fold(f32::NAN, f32::max);
        }
    }
    a
}

pub struct SceneTerrain {
    /// Level crossings (`Crossing`): the ground off the asphalt is kept at or below the
    /// rails' tops across the track's formation.
    xings: Vec<Crossing>,
    grid: Grid,
    cover: CoverGrid,
    roads: Vec<RoadRt>,
    patches: Vec<PatchRt>,
    islands: Vec<IslandRt>,
    /// Each road's own number and its whole road's ends (`piece`).
    pieces: Vec<crate::format::RoadPiece>,
    /// The routes' numbers and outlines (`world::outline`).
    routes: Vec<(u32, Vec<crate::format::RoadSample>)>,
    /// Zebra crossings (painted bars on the asphalt).
    zebras: Vec<ZebraRt>,
    /// Per road, per sample: a junction section (`junction_sections`), made on first use.
    jsec: Vec<std::sync::OnceLock<Vec<bool>>>,
    /// Per road: its edge lines' 0.5 m pieces in junction sections (`edge_paint`), made on
    /// first use.
    epaint: Vec<std::sync::OnceLock<EdgePaint>>,
    sea_level: f64,
    waters: Vec<crate::format::Water>,
    /// Which water body lies where (`Scene::water`).
    water: crate::lattice::Dense,
    /// Per cell of `water`: the level of the highest water body within `WATER_SHORE` of
    /// it (NaN = none), made at load.
    water_shore: Vec<f32>,
    ix0: f64,
    iz0: f64,
    icell: f64,
    inx: usize,
    inz: usize,
    start: Vec<u32>,
    items: Vec<(u16, u32)>,
    cell_patch: Vec<u16>,
    /// The patch a cell held before `cell_patch` took it (two patches' rectangles in one
    /// index cell): looked at where the other does not reach.
    cell_patch2: Vec<u16>,
    rough: Roughness,
    /// The scene's waves scaled to a stone street's (`STONE_GD0`): their amplitude's ratio.
    stone_k: f64,
    rough_scale: AtomicU64,
    /// Wet ground (see `set_moisture`).
    wet: AtomicBool,
    near: SampleIndex,
    /// Per structure: the index of its bridge group (`Scene::bridge_groups`), or `u32::MAX`.
    bridge_group: Vec<u32>,
    /// Ground made once as triangles, as drawn (`ground`): the railway's bed, kerbs,
    /// platforms, rail decks' tops and the earth behind walls (`backfill`), felt by
    /// `level_height`.
    ground: crate::ground::GroundSets,
}

/// Per road, a bounding-box tree over runs of consecutive open (not CLOSED) samples, for
/// exact nearest-sample queries: a query only opens the boxes that can still hold a
/// sample nearer than the best so far, whatever the distance to the road.
struct SampleIndex {
    roads: Vec<SampleTree>,
}

/// Nodes in depth-first order; a node's children are `k + 1` and `right`. Leaves cover
/// `open[lo..hi]` (at most `LEAF` samples).
struct SampleTree {
    open: Vec<u32>,
    pts: Vec<[f64; 2]>,
    nodes: Vec<SampleNode>,
}

#[derive(Clone, Copy)]
struct SampleNode {
    bb: [f64; 4],
    lo: u32,
    hi: u32,
    /// Second child (0 for a leaf).
    right: u32,
}

impl SampleTree {
    const LEAF: usize = 8;

    fn new(samples: &[RoadSample]) -> SampleTree {
        let open: Vec<u32> = (0..samples.len() as u32).filter(|&i| samples[i as usize].flags & flags::CLOSED == 0).collect();
        let pts: Vec<[f64; 2]> = open.iter().map(|&i| samples[i as usize].p).collect();
        let mut t = SampleTree { open, pts, nodes: Vec::new() };
        if !t.open.is_empty() {
            t.build(0, t.open.len());
        }
        t
    }

    fn build(&mut self, lo: usize, hi: usize) -> usize {
        let mut bb = [f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY];
        for p in &self.pts[lo..hi] {
            bb = [bb[0].min(p[0]), bb[1].max(p[0]), bb[2].min(p[1]), bb[3].max(p[1])];
        }
        let k = self.nodes.len();
        self.nodes.push(SampleNode { bb, lo: lo as u32, hi: hi as u32, right: 0 });
        if hi - lo > Self::LEAF {
            let mid = lo + (hi - lo) / 2;
            self.build(lo, mid);
            let r = self.build(mid, hi);
            self.nodes[k].right = r as u32;
        }
        k
    }

    /// Lower bound of the squared distance from (x, z) to the samples in node `k` (never
    /// above the distance computed for any of them: rounding is monotonic).
    #[inline]
    fn bound(&self, k: usize, x: f64, z: f64) -> f64 {
        let b = &self.nodes[k].bb;
        let dx = (b[0] - x).max(x - b[1]).max(0.0);
        let dz = (b[2] - z).max(z - b[3]).max(0.0);
        dx * dx + dz * dz
    }

    /// The nearest open sample to (x, z) within squared distance `limit` (inclusive):
    /// (d², sample index), the lowest index among equally near samples (as a linear scan).
    fn nearest(&self, x: f64, z: f64, limit: f64) -> Option<(f64, usize)> {
        if self.nodes.is_empty() {
            return None;
        }
        let mut best: Option<(f64, usize)> = None;
        let mut stack = [0u32; 64];
        let mut n = 0;
        let bound0 = self.bound(0, x, z);
        if bound0 > limit {
            return None;
        }
        stack[0] = 0;
        n += 1;
        while n > 0 {
            n -= 1;
            let k = stack[n] as usize;
            let cut = best.map_or(limit, |b| b.0);
            if self.bound(k, x, z) > cut {
                continue;
            }
            let node = self.nodes[k];
            if node.right == 0 {
                for j in node.lo as usize..node.hi as usize {
                    let p = self.pts[j];
                    let d2 = (p[0] - x).powi(2) + (p[1] - z).powi(2);
                    let i = self.open[j] as usize;
                    if d2 <= limit && best.is_none_or(|b| d2 < b.0 || (d2 == b.0 && i < b.1)) {
                        best = Some((d2, i));
                    }
                }
                continue;
            }
            // Nearer child last (popped first).
            let (a, b) = (k + 1, node.right as usize);
            let (ba, bb) = (self.bound(a, x, z), self.bound(b, x, z));
            let (first, second) = if ba <= bb { (a, b) } else { (b, a) };
            stack[n] = second as u32;
            stack[n + 1] = first as u32;
            n += 2;
        }
        best
    }
}

impl SampleIndex {
    fn new(roads: &[RoadRt]) -> SampleIndex {
        SampleIndex { roads: roads.iter().map(|r| SampleTree::new(&r.samples)).collect() }
    }
}

impl SceneTerrain {
    pub fn new(scene: &Scene) -> SceneTerrain {
        let mut t = SceneTerrain::bare(scene);
        t.lay_ground_set(scene);
        t
    }

    /// The terrain without its ground set (`ground`): what [`SceneTerrain::ground_at`] reads.
    pub(crate) fn bare(scene: &Scene) -> SceneTerrain {
        let mut roads = Vec::new();
        // The railway's formation beside a road: the road's embankment fades out before it
        // (a road and the track side by side on the coast each keep their own level).
        let rail = crate::shapes::SegIndex::new(scene.railway.iter().map(|l| l.pts.iter().map(|p| [p[0], p[2]]).collect()).collect(), 16.0);
        let portals: Vec<[f64; 2]> = scene.scenery.iter().filter(|sc| sc.kind == crate::format::scenery::PORTAL && !sc.pts.is_empty()).map(|sc| [sc.pts[0][0], sc.pts[0][2]]).collect();
        // (each road's own number and the whole road's ends: a part's as its file has them, a
        // whole scene's worked out here, the same numbers)
        let pieces = if scene.world.roads.len() == scene.roads.len() { scene.world.roads.clone() } else { crate::world::whole_pieces(scene) };
        for (ri, r) in scene.roads.iter().enumerate() {
            let ss = &r.samples;
            let segs: Vec<Seg> = ss
                .windows(2)
                .map(|w| {
                    Seg::new(w[0].p, [w[1].p[0] - w[0].p[0], w[1].p[1] - w[0].p[1]], w[0].n, [w[1].n[0] - w[0].n[0], w[1].n[1] - w[0].n[1]], w[0].s, w[1].s - w[0].s)
                })
                .collect();
            let street = r.kind == RoadKind::Street;
            let form = |s: &RoadSample, k: usize| s.hw[k] + s.verge.max(s.kerb[k]);
            // (a part's road is a piece of a whole road: its widest formation and its first
            // section's length are the whole road's, `format::RoadPiece`, so the piece gets
            // the same surface)
            let half = ss.iter().map(|s| form(s, 0).max(form(s, 1))).fold(pieces[ri].half, f64::max);
            let reach = half + if street { STREET_BLEND } else { BLEND1 };
            let mut lim = inner_limits(ss, pieces[ri].ds0);
            let mut hold = vec![[false; 2]; ss.len()];
            if !street && !scene.railway.is_empty() {
                let mut cap = vec![[f64::INFINITY; 2]; ss.len()];
                for (i, ((c, hd), s)) in cap.iter_mut().zip(hold.iter_mut()).zip(ss).enumerate() {
                    let Some(n) = rail.nearest(s.p, form(s, 0).max(form(s, 1)) + BLEND1 + RAIL_HALF) else { continue };
                    // (only where the track runs beside the road, not where it crosses)
                    let rl = rail.line(n.line);
                    let (a, b) = (rl[n.seg], rl[(n.seg + 1).min(rl.len() - 1)]);
                    let td = [b[0] - a[0], b[1] - a[1]];
                    let q = ss[(i + 1).min(ss.len() - 1)].p;
                    let p0 = ss[i.saturating_sub(1)].p;
                    let rd = [q[0] - p0[0], q[1] - p0[1]];
                    let cos = (td[0] * rd[0] + td[1] * rd[1]).abs() / (td[0].hypot(td[1]) * rd[0].hypot(rd[1])).max(1e-9);
                    // (or where it ends beside the road: at a tunnel portal under or by it,
                    // the embankment would bury the track's last metres)
                    let at_end = [rl[0], rl[rl.len() - 1]].iter().any(|e| (e[0] - n.p[0]).hypot(e[1] - n.p[1]) < 3.0);
                    let v = [n.p[0] - s.p[0], n.p[1] - s.p[1]];
                    let lat = v[0] * s.n[0] + v[1] * s.n[1];
                    let k = (lat >= 0.0) as usize;
                    // On a tunnel portal's approach, where the fade would reach over the
                    // track (the track abreast of the section, not off past it), a vertical
                    // retaining wall holds the road at its formation edge: the track and
                    // the portal's arch stay clear at formation level.
                    // (or the track's end at the portal within 6 m along the road: the
                    // headwall's ends under the road's edge)
                    let along2 = v[0].hypot(v[1]).powi(2) - lat * lat;
                    let abreast = along2 < 4.0 || (at_end && along2 < 36.0);
                    let by_portal = portals.iter().any(|q| (q[0] - n.p[0]).hypot(q[1] - n.p[1]) < PORTAL_APPROACH);
                    if by_portal && abreast && lat.abs() - RAIL_HALF < form(s, k) + RAIL_FADE {
                        hd[k] = true;
                        c[k] = (lat.abs() - RAIL_HALF).max(form(s, k));
                        continue;
                    }
                    if cos < 0.85 && !at_end {
                        continue;
                    }
                    // (the fade at least RAIL_FADE wide: no step at the formation's edge)
                    c[k] = (lat.abs() - RAIL_HALF).max(form(s, k) + RAIL_FADE);
                }
                // (eased along the road: at most 0.5 m of change per metre, so the fade's end
                // does not swing across the ground between neighbouring sections)
                for k in 0..2 {
                    for i in 1..cap.len() {
                        let ds = (ss[i].s - ss[i - 1].s).abs();
                        cap[i][k] = cap[i][k].min(cap[i - 1][k] + 0.5 * ds);
                    }
                    for i in (0..cap.len().saturating_sub(1)).rev() {
                        let ds = (ss[i + 1].s - ss[i].s).abs();
                        cap[i][k] = cap[i][k].min(cap[i + 1][k] + 0.5 * ds);
                    }
                }
                for (l, c) in lim.iter_mut().zip(&cap) {
                    for k in 0..2 {
                        l[k] = l[k].min(c[k]);
                    }
                }
            }
            if street {
                for (l, s) in lim.iter_mut().zip(ss) {
                    for k in 0..2 {
                        l[k] = l[k].min(form(s, k) + STREET_BLEND);
                    }
                }
            }
            let mut gaps: Vec<Gap> = scene
                .structures
                .iter()
                .enumerate()
                .filter(|(_, st)| st.road as usize == ri && st.kind != StructKind::Culvert)
                .map(|(index, st)| Gap { s: [st.s[0].min(st.s[1]), st.s[0].max(st.s[1])], kind: st.kind, half: st.half, height: st.height, index })
                .collect();
            gaps.sort_by(|a, b| a.s[0].total_cmp(&b.s[0]));
            let gap_end = gaps.iter().scan(f64::NEG_INFINITY, |m, g| {
                *m = m.max(g.s[1]);
                Some(*m)
            }).collect();
            let wallw = {
                let in_gap = |q: &RoadSample| gaps.iter().any(|g| q.s > g.s[0] - 1.0 && q.s < g.s[1] + 1.0);
                wall_weights(ss, &|i| ss[i].flags & flags::CLOSED == 0 && !in_gap(&ss[i]))
            };
            let len = pieces[ri].s1 - pieces[ri].s0;
            let turns = turns(ss.len(), pieces[ri].ds0, |i| (ss[i].p, ss[i].n, ss[i].hw.map(|w| w + PAST_PAVING)));
            let longest_turn = turns.iter().map(|w| w.1 - w.0).max().unwrap_or(0);
            roads.push(RoadRt { lim, hold, wallw, samples: ss.clone(), segs, turns, longest_turn, group_ends: vec![None; gaps.len()], grouped: Vec::new(), gaps, gap_end, reach, street, len });
        }
        let islands: Vec<IslandRt> = scene.islands.iter().filter(|i| i.pts.len() >= 3).map(island_rt).collect();
        // (where stone streets run: a patch near one may hold setts)
        let stone_at: Vec<[f64; 2]> = scene.roads.iter().flat_map(|r| r.samples.iter().filter(|s| s.surf == surf::STONE).map(|s| s.p)).collect();
        let patches: Vec<PatchRt> = scene
            .patches
            .iter()
            .map(|p| {
                let x1 = p.x0 + p.cell * (p.nx - 1) as f64;
                let z1 = p.z0 + p.cell * (p.nz - 1) as f64;
                // (every island reaching into the patch's rectangle: one across the border
                // of two patches is raised in both, each over its own part)
                let isl: Vec<usize> = islands.iter().enumerate().filter(|(_, i)| i.bb[0] <= x1 && i.bb[1] >= p.x0 && i.bb[2] <= z1 && i.bb[3] >= p.z0).map(|(k, _)| k).collect();
                // (the retaining walls through the patch: their whole lines, for the fade
                // from their own ends)
                let holding: Vec<&crate::format::Wall> = scene.walls.iter().filter(|w| crate::format::wall::holds_ground(w.kind) && w.pts.len() >= 2).collect();
                let ends: Vec<[f64; 2]> = holding.iter().flat_map(|w| [w.pts[0], w.pts[w.pts.len() - 1]]).collect();
                let cuts: Vec<CutWall> = holding
                    .iter()
                    .filter_map(|w| {
                        let bb = w.pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, q| [b[0].min(q[0]), b[1].max(q[0]), b[2].min(q[1]), b[3].max(q[1])]);
                        let bb = [bb[0] - WALL_CUT, bb[1] + WALL_CUT, bb[2] - WALL_CUT, bb[3] + WALL_CUT];
                        (bb[0] <= x1 && bb[1] >= p.x0 && bb[2] <= z1 && bb[3] >= p.z0).then(|| {
                            let mut cum = vec![0.0];
                            for s in w.pts.windows(2) {
                                cum.push(cum[cum.len() - 1] + (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1]));
                            }
                            let free = [w.pts[0], w.pts[w.pts.len() - 1]].map(|e| ends.iter().filter(|q| (q[0] - e[0]).hypot(q[1] - e[1]) < 0.5).count() <= 1);
                            // (1 um of slack over `WALL_CUT`: rounding of the nearest point never lets a skipped
                            // point count)
                            let e = WALL_CUT + 1e-6;
                            let seg_bb = w.pts.windows(2).map(|s| [s[0][0].min(s[1][0]) - e, s[0][0].max(s[1][0]) + e, s[0][1].min(s[1][1]) - e, s[0][1].max(s[1][1]) + e]).collect();
                            CutWall { pts: w.pts.clone(), cum, bb, seg_bb, free }
                        })
                    })
                    .collect();
                let cut_grid = CutGrid::build(p.x0, p.z0, x1, z1, &cuts);
                let setts = scene
                    .paint
                    .iter()
                    .filter(|q| q.kind == crate::format::paint::SETTS && q.pts.len() >= 3)
                    .map(|q| (q.pts.clone(), q.pts.iter().fold([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY], |b, v| [b[0].min(v[0]), b[1].max(v[0]), b[2].min(v[1]), b[3].max(v[1])])))
                    .filter(|(_, bb)| bb[0] <= x1 && bb[1] >= p.x0 && bb[2] <= z1 && bb[3] >= p.z0)
                    .collect();
                let island_index = IslandIndex::build(p.x0, p.z0, x1, z1, &isl, &islands);
                let setts: Vec<(Vec<[f64; 2]>, [f64; 4])> = setts;
                let reach = STREET_BLEND + 12.0;
                let stone = !setts.is_empty() || stone_at.iter().any(|q| q[0] >= p.x0 - reach && q[0] <= x1 + reach && q[1] >= p.z0 - reach && q[1] <= z1 + reach);
                let lay = if stone { (0..(p.nx - 1) * (p.nz - 1)).map(|_| AtomicU16::new(LAY_UNKNOWN)).collect() } else { Vec::new() };
                PatchRt { p: p.clone(), island_index, setts, stone, lay, place: std::sync::OnceLock::new(), cuts, cut_grid }
            })
            .collect();
        // Cell index: for each cell, the segment of each road nearest the cell centre among
        // those whose reach overlaps the cell (at most MAX_HITS roads, nearest first).
        let icell = 8.0;
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let mut boxes: Vec<(usize, usize, [f64; 4])> = Vec::new();
        for (ri, r) in roads.iter().enumerate() {
            let last = r.segs.len() - 1;
            for (i, s) in r.segs.iter().enumerate() {
                let e = r.reach;
                let mut xs = vec![s.c0[0], s.c0[0] + s.dc[0]];
                let mut zs = vec![s.c0[1], s.c0[1] + s.dc[1]];
                let c1 = [s.c0[0] + s.dc[0], s.c0[1] + s.dc[1]];
                let n1 = [s.n0[0] + s.dn[0], s.n0[1] + s.dn[1]];
                for (c, n) in [(s.c0, s.n0), (c1, n1)] {
                    for k in [-1.0, 1.0] {
                        xs.push(c[0] + k * e * n[0]);
                        zs.push(c[1] + k * e * n[1]);
                    }
                }
                // Past the ends the embankment continues for BLEND1 + formation.
                if i == 0 || i == last {
                    let (c, n, sign) = if i == 0 { (s.c0, s.n0, -1.0) } else { (c1, n1, 1.0) };
                    let tng = [n[1], -n[0]];
                    for k in [-1.0, 1.0] {
                        xs.push(c[0] + sign * e * tng[0] + k * e * n[0]);
                        zs.push(c[1] + sign * e * tng[1] + k * e * n[1]);
                    }
                }
                let bb = [
                    xs.iter().copied().fold(f64::INFINITY, f64::min),
                    xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                    zs.iter().copied().fold(f64::INFINITY, f64::min),
                    zs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                ];
                lo = [lo[0].min(bb[0]), lo[1].min(bb[2])];
                hi = [hi[0].max(bb[1]), hi[1].max(bb[3])];
                boxes.push((ri, i, bb));
            }
        }
        for p in &patches {
            lo = [lo[0].min(p.p.x0), lo[1].min(p.p.z0)];
            hi = [hi[0].max(p.p.x0 + p.p.cell * (p.p.nx - 1) as f64), hi[1].max(p.p.z0 + p.p.cell * (p.p.nz - 1) as f64)];
        }
        // (nothing to index; a world tile with no road may still hold a junction patch's
        // edge: then the index covers the patch)
        if boxes.is_empty() && patches.is_empty() {
            lo = [0.0, 0.0];
            hi = [1.0, 1.0];
        }
        // (in a world scene the cells lie on whole multiples of the cell in the frame, so
        // a tile's cells are the whole area's)
        if scene.world.frame.is_some() {
            lo = [(lo[0] / icell).floor() * icell, (lo[1] / icell).floor() * icell];
        }
        let inx = (((hi[0] - lo[0]) / icell).ceil() as usize).max(1);
        let inz = (((hi[1] - lo[1]) / icell).ceil() as usize).max(1);
        // Per cell: (road, segment, distance², last segment of the pass) best per road.
        let mut best: Vec<Vec<(u16, u32, f64, u32)>> = vec![Vec::new(); inx * inz];
        // Every covering segment first (see below).
        let mut street_raw: Vec<Vec<(u16, u32, f64)>> = vec![Vec::new(); inx * inz];
        for &(ri, i, bb) in &boxes {
            let s = &roads[ri].segs[i];
            let mid = [s.c0[0] + 0.5 * s.dc[0], s.c0[1] + 0.5 * s.dc[1]];
            let i0 = ((bb[0] - lo[0]) / icell).floor().max(0.0) as usize;
            let i1 = (((bb[1] - lo[0]) / icell).floor() as usize).min(inx - 1);
            let k0 = ((bb[2] - lo[1]) / icell).floor().max(0.0) as usize;
            let k1 = (((bb[3] - lo[1]) / icell).floor() as usize).min(inz - 1);
            for ix in i0..=i1 {
                for iz in k0..=k1 {
                    let cx = lo[0] + (ix as f64 + 0.5) * icell;
                    let cz = lo[1] + (iz as f64 + 0.5) * icell;
                    let d2 = (cx - mid[0]).powi(2) + (cz - mid[1]).powi(2);
                    street_raw[iz * inx + ix].push((ri as u16, i as u32, d2));
                }
            }
        }
        // A road may pass a cell more than once (a loop round a block, the two legs of a
        // hairpin): one entry per pass, its segment nearest the cell's centre, where a pass
        // is a local minimum of that distance along the road standing out by 3 m (or a
        // run of consecutive segments of its own). A walk from one leg of a hairpin can end
        // on that leg and miss the point on the other: the nearer of the passes found wins
        // at lookup. (With one entry per road and cell, the leg nearest the cell's centre
        // gave the ground between a hairpin's legs its embankment cell by cell: faces of up
        // to 5 m on the 8 m cell lines at the route's hairpin at km 1.)
        const PROMINENCE: f64 = 3.0;
        for (cell, raw) in best.iter_mut().zip(&street_raw) {
            let mut j = 0;
            while j < raw.len() {
                // One run: same road, consecutive segments.
                let mut k = j + 1;
                while k < raw.len() && raw[k].0 == raw[j].0 && raw[k].1 <= raw[k - 1].1 + 2 {
                    k += 1;
                }
                let run = &raw[j..k];
                let mut min = (f64::INFINITY, 0usize);
                let mut max = f64::NEG_INFINITY;
                let mut falling = true;
                for (q, e) in run.iter().enumerate() {
                    let d = e.2.sqrt();
                    if falling {
                        if d < min.0 {
                            min = (d, q);
                        } else if d > min.0 + PROMINENCE {
                            let m = run[min.1];
                            cell.push((m.0, m.1, m.2, m.1));
                            falling = false;
                            max = d;
                        }
                    } else if d > max {
                        max = d;
                    } else if d < max - PROMINENCE {
                        falling = true;
                        min = (d, q);
                    }
                }
                if falling {
                    let m = run[min.1];
                    cell.push((m.0, m.1, m.2, m.1));
                }
                j = k;
            }
        }
        let mut start = Vec::with_capacity(inx * inz + 1);
        let mut items = Vec::new();
        for cell in &mut best {
            start.push(items.len() as u32);
            // Priority order (road index), at most MAX_HITS of the nearest.
            if cell.len() > MAX_HITS {
                cell.sort_by(|a, b| a.2.total_cmp(&b.2));
                cell.truncate(MAX_HITS);
            }
            cell.sort_by_key(|e| (e.0, e.1));
            items.extend(cell.iter().map(|e| (e.0, e.1)));
        }
        start.push(items.len() as u32);
        let mut cell_patch = vec![NO_PATCH; inx * inz];
        let mut cell_patch2 = vec![NO_PATCH; inx * inz];
        for (pi, p) in patches.iter().enumerate() {
            let p = &p.p;
            let i0 = ((p.x0 - lo[0]) / icell).floor().max(0.0) as usize;
            let k0 = ((p.z0 - lo[1]) / icell).floor().max(0.0) as usize;
            // (squares side by side: the cell past a side is the next one's alone)
            let last = |v: f64| if p.within.is_empty() { v.floor() } else { v.ceil() - 1.0 } as usize;
            let i1 = last((p.x0 + p.cell * (p.nx - 1) as f64 - lo[0]) / icell).min(inx - 1);
            let k1 = last((p.z0 + p.cell * (p.nz - 1) as f64 - lo[1]) / icell).min(inz - 1);
            for iz in k0..=k1 {
                for ix in i0..=i1 {
                    let c = iz * inx + ix;
                    if cell_patch[c] != NO_PATCH {
                        cell_patch2[c] = cell_patch[c];
                    }
                    cell_patch[c] = pi as u16;
                }
            }
        }
        // (a road is rough by its own number, tabulated over the whole road's stations: a
        // piece of it is rough as the whole)
        let spans: Vec<(u64, f64, f64, f64)> = pieces.iter().map(|p| (p.id as u64, p.s0, p.s1, p.half)).collect();
        let mut t = SceneTerrain {
            routes: (scene.roads.iter().zip(&pieces).filter(|(r, _)| r.kind == crate::RoadKind::Main)).map(|(r, p)| (p.id, crate::world::outline(&r.samples).copied().collect())).collect(),
            pieces,
            xings: Vec::new(),
            grid: scene.grid.clone(),
            cover: scene.cover.clone(),
            patches,
            islands,
            zebras: scene.paint.iter().filter_map(ZebraRt::new).collect(),
            jsec: (0..roads.len()).map(|_| std::sync::OnceLock::new()).collect(),
            epaint: (0..roads.len()).map(|_| std::sync::OnceLock::new()).collect(),
            sea_level: scene.sea_level,
            waters: scene.waters.clone(),
            water: scene.water.clone(),
            water_shore: water_shore(&scene.water, &scene.waters),
            ix0: lo[0],
            iz0: lo[1],
            icell,
            inx,
            inz,
            start,
            items,
            cell_patch,
            cell_patch2,
            rough: Roughness::new(&scene.rough, &spans),
            stone_k: if scene.rough.gd0 > 0.0 { (STONE_GD0 / scene.rough.gd0).sqrt() } else { 0.0 },
            rough_scale: AtomicU64::new(1.0f64.to_bits()),
            wet: AtomicBool::new(false),
            near: SampleIndex::new(&roads),
            roads,
            bridge_group: {
                let mut v = vec![u32::MAX; scene.structures.len()];
                for (gi, g) in scene.bridge_groups.iter().enumerate() {
                    for &k in g {
                        if let Some(x) = v.get_mut(k as usize) {
                            *x = gi as u32;
                        }
                    }
                }
                v
            },
            ground: crate::ground::GroundSets::empty(),
        };
        // The bridge groups' end lines (`RoadRt::group_ends`).
        for (gi, g) in scene.bridge_groups.iter().enumerate() {
            let g: Vec<usize> = g.iter().map(|&k| k as usize).collect();
            if g.iter().any(|&k| k >= scene.structures.len() || scene.structures[k].road as usize >= t.roads.len()) {
                continue;
            }
            let gd = crate::shapes::group_deck(&scene.roads, &scene.structures, &g);
            if gd.secs.len() < 2 {
                continue;
            }
            let (a0, a1) = (gd.secs[0].0 - 0.02, gd.secs[gd.secs.len() - 1].0 + 0.02);
            for r in t.roads.iter_mut() {
                for (k, gp) in r.gaps.iter().enumerate() {
                    if t.bridge_group.get(gp.index).is_some_and(|&x| x as usize == gi) {
                        r.group_ends[k] = Some((gd.o, gd.u, a0, a1));
                    }
                }
            }
        }
        for r in t.roads.iter_mut() {
            r.grouped = (0..r.gaps.len()).filter(|&k| r.group_ends[k].is_some()).map(|k| k as u32).collect();
        }
        t.xings = t.find_crossings(scene);
        t
    }

    /// Lays the ground set of `scene`, whose [`SceneTerrain::bare`] this is. (The earth behind
    /// walls is made here, against the ground without the set: `ground` is still empty.)
    pub(crate) fn lay_ground_set(&mut self, scene: &Scene) {
        self.ground = crate::ground::GroundSets::new(self, scene);
    }

    /// The same terrain without the ground set (`ground`) but for the earth behind walls
    /// (`Part::Fill`, `Part::WallTop`, felt as before the set): the model alone, as before
    /// the railway's bed was felt. For the tests that hold the two against each other.
    pub fn without_ground_set(mut self) -> SceneTerrain {
        self.ground = self.ground.fill_only();
        self
    }

    /// The ground set (`ground`): chunks' triangles, built on first use.
    pub fn ground_sets(&self) -> &crate::ground::GroundSets {
        &self.ground
    }

    /// Chunk `key`'s ground set (built now if it was not yet), `None` where it holds
    /// nothing.
    pub fn ground_chunk(&self, key: crate::ground::Key) -> Option<&crate::ground::GroundChunk> {
        self.ground.chunk(self, key)
    }

    /// The ground set's highest ground at or under `ymax` at (x, z), with its part.
    #[inline]
    pub fn set_top(&self, x: f64, z: f64, ymax: f64) -> Option<(f64, crate::ground::Part)> {
        self.ground.top(self, x, z, ymax)
    }

    /// The earth behind scene wall `wi` if it holds ground (`backfill`): its strip, the
    /// source of the ground set's `Part::Fill` and `Part::WallTop` triangles.
    pub fn backfill(&self, wi: usize) -> Option<&crate::backfill::Backfill> {
        self.ground.backfill(wi)
    }

    /// The level crossings: runs of track points on a road's asphalt at grade (off any
    /// structure, more than 35 degrees to the road, the rails' tops within 0.25 m of its
    /// surface - as the baker holds them), each extended `XING_EXT` m both ways.
    fn find_crossings(&self, scene: &Scene) -> Vec<Crossing> {
        let mut out = Vec::new();
        for l in &scene.railway {
            let n = l.pts.len();
            let on: Vec<Option<(usize, [f64; 2], [f64; 2])>> = (0..n)
                .map(|i| {
                    let p = l.pts[i];
                    let (a, b) = (l.pts[i.saturating_sub(1)], l.pts[(i + 1).min(n - 1)]);
                    let dl = (b[0] - a[0]).hypot(b[2] - a[2]).max(1e-9);
                    let dir = [(b[0] - a[0]) / dl, (b[2] - a[2]) / dl];
                    self.hits(p[0], p[2]).into_iter().flatten().find_map(|h| {
                        let sn = self.roads[h.road].samples[h.seg].n;
                        let ok = h.beyond == 0.0
                            && h.gap == NO_GAP
                            && h.d.abs() < h.lat.asphalt(h.d)
                            && (sn[1] * dir[0] - sn[0] * dir[1]).abs() < 0.82
                            && (self.plane(&h, p[0], p[2], self.roughness_scale()) - (p[1] + RAIL_TOP)).abs() < 0.25;
                        ok.then_some((h.road, [sn[1], -sn[0]], h.lat.hw))
                    })
                })
                .collect();
            let mut i = 0;
            while i < n {
                let Some((road, road_dir, hw)) = on[i] else {
                    i += 1;
                    continue;
                };
                let mut j = i;
                while j + 1 < n && on[j + 1].is_some() {
                    j += 1;
                }
                let k = (XING_EXT / 2.0).ceil() as usize;
                let (a, b) = (i.saturating_sub(k), (j + k).min(n - 1));
                let pts: Vec<[f64; 3]> = l.pts[a..=b].iter().map(|p| [p[0], p[1] + RAIL_TOP, p[2]]).collect();
                let c = l.pts[(i + j) / 2];
                let r = XING_HALF + 8.0;
                let bb = [
                    pts.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min) - r,
                    pts.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max) + r,
                    pts.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min) - r,
                    pts.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max) + r,
                ];
                out.push(Crossing { pts, road, centre: [c[0], c[2]], road_dir, hw, bb });
                i = j + 1;
            }
        }
        out
    }

    /// The level crossings.
    pub fn crossings(&self) -> &[Crossing] {
        &self.xings
    }

    /// The crossing road's surface (the model's level nearest `y`) where (x, z) lies on the
    /// asphalt of a level crossing's road (or within `reach` of its edge) within the
    /// crossing's reach, else `None`.
    pub fn crossing_road(&self, x: f64, z: f64, y: f64, reach: f64) -> Option<f64> {
        self.crossing_road_with(x, z, y, reach, self.roughness_scale())
    }

    /// `crossing_road` with the road roughness at scale `rk` (0: the roughness-free model,
    /// as the ground set is built from).
    pub(crate) fn crossing_road_with(&self, x: f64, z: f64, y: f64, reach: f64, rk: f64) -> Option<f64> {
        let on = self.xings.iter().any(|c| {
            x >= c.bb[0] && x <= c.bb[1] && z >= c.bb[2] && z <= c.bb[3] && self.hits(x, z).iter().flatten().any(|h| h.road == c.road && h.beyond == 0.0 && h.d.abs() <= h.lat.asphalt(h.d) + reach)
        });
        // (the earth behind walls read from its walls, not from the set's chunks: this is
        // asked while a chunk's bed is built, `GroundSets::fill_direct`)
        on.then(|| self.level_with_rk(x, z, y, self.ground.fill_direct(x, z), rk))
    }

    /// Whether (x, z) lies more than `inside` inside the asphalt's edge of a road (not past
    /// its ends) whose surface there, with the road roughness at scale `rk`, is within
    /// `near` of `y` (a road at another level, under a bridge or over a tunnel, does not
    /// count).
    ///
    /// The roads are `hits`', which keeps one pass of a road that passes (x, z) twice: the
    /// nearer (inside its formation first, then the smaller offset), and the other too only where
    /// one is a bridge or a tunnel over or under the other. On the hairpin of Via
    /// Dante Alighieri the two legs' formations overlap at the inner corner, where the
    /// inner edge folds: a point there is judged by the leg it is nearer to, and can be off
    /// that leg's asphalt while it lies on the other leg's (the kerb's cut follows the
    /// nearer leg; `the_asphalt_beside_a_kerb_is_mains` leaves those points out, bounded).
    pub(crate) fn on_asphalt_with(&self, x: f64, z: f64, y: f64, inside: f64, near: f64, rk: f64) -> bool {
        self.hits(x, z).iter().flatten().any(|h| h.beyond == 0.0 && h.lat.asphalt(h.d) - h.d.abs() > inside && (self.plane(h, x, z, rk) - y).abs() <= near)
    }

    /// Highest ground allowed at (x, z) by the level crossings: the rails' tops (less 2 cm)
    /// within `XING_HALF` of the track, rising at `XING_EASE` beyond that and past the
    /// crossing's ends (infinite away from every crossing).
    #[inline]
    fn xing_cap(&self, x: f64, z: f64) -> f64 {
        let mut cap = f64::INFINITY;
        for c in &self.xings {
            if x < c.bb[0] || x > c.bb[1] || z < c.bb[2] || z > c.bb[3] {
                continue;
            }
            let m = c.pts.len();
            for (k, w) in c.pts.windows(2).enumerate() {
                let d = [w[1][0] - w[0][0], w[1][2] - w[0][2]];
                let dd = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
                let t = ((x - w[0][0]) * d[0] + (z - w[0][2]) * d[1]) / dd;
                let tc = if k == 0 { t.min(1.0) } else if k + 2 == m { t.max(0.0) } else { t.clamp(0.0, 1.0) };
                let tq = tc.clamp(0.0, 1.0);
                let q = [w[0][0] + tq * d[0], w[0][2] + tq * d[1]];
                let e = (x - q[0]).hypot(z - q[1]);
                let y = w[0][1] + tq * (w[1][1] - w[0][1]);
                // (past the run's first or last point: the distance beyond it)
                let ext = if tc < 0.0 { -tc * dd.sqrt() } else if tc > 1.0 { (tc - 1.0) * dd.sqrt() } else { 0.0 };
                let lat = if ext > 0.0 { (e * e - ext * ext).max(0.0).sqrt() } else { e };
                cap = cap.min(y - 0.02 + XING_EASE * ((lat - XING_HALF).max(0.0) + ext));
            }
        }
        cap
    }

    /// `b` (a base level at (x, z) with these hits) kept under the level crossings' cap
    /// off the asphalt (blended in over the first `XING_EDGE` past the asphalt's edge).
    #[inline]
    fn xing_clip(&self, b: f64, x: f64, z: f64, hits: &[Option<Hit>]) -> f64 {
        if self.xings.is_empty() {
            return b;
        }
        let cap = self.xing_cap(x, z);
        if cap >= b {
            return b;
        }
        let mut w = 1.0f64;
        for h in hits.iter().flatten() {
            if h.beyond == 0.0 && h.gap == NO_GAP && h.d.abs() <= h.lat.formation(h.d) {
                w = w.min(smoothstep((h.d.abs() - h.lat.asphalt(h.d)) / XING_EDGE));
            }
        }
        b + (cap - b) * w
    }

    /// Global roughness scale (0 = glass-smooth, 1 = as baked). Applies at once to every
    /// height query (physics and anything built afterwards).
    pub fn set_roughness(&self, k: f64) {
        self.rough_scale.store(k.max(0.0).to_bits(), Ordering::Relaxed);
    }
    /// The routes' numbers and outlines (`roads::Roads::routes`).
    pub fn routes(&self) -> &[(u32, Vec<crate::format::RoadSample>)] {
        &self.routes
    }
    pub fn roughness_scale(&self) -> f64 {
        f64::from_bits(self.rough_scale.load(Ordering::Relaxed))
    }
    /// Dry (the default) or wet ground: picks the soils off the road (`soil_of`). Applies
    /// at once to every ground query. A replay is exact only with the moisture it was
    /// driven in.
    pub fn set_moisture(&self, m: Moisture) {
        self.wet.store(m == Moisture::Wet, Ordering::Relaxed);
    }
    pub fn moisture(&self) -> Moisture {
        if self.wet.load(Ordering::Relaxed) {
            Moisture::Wet
        } else {
            Moisture::Dry
        }
    }
    pub fn roughness(&self) -> &Roughness {
        &self.rough
    }

    pub fn sea_level(&self) -> f64 {
        self.sea_level
    }
    /// Whether the scene has a sea (`format::NO_SEA`).
    pub fn has_sea(&self) -> bool {
        self.sea_level > crate::format::NO_SEA + 1.0
    }
    /// The scene's lakes and reservoirs.
    pub fn waters(&self) -> &[crate::format::Water] {
        &self.waters
    }
    /// Which water body lies where: per cell 0, or 1 + its index in `waters` (empty when
    /// there are none).
    pub fn water_cells(&self) -> &crate::lattice::Dense {
        &self.water
    }
    fn water_cell(&self, x: f64, z: f64) -> Option<usize> {
        let w = &self.water;
        if w.is_empty() {
            return None;
        }
        let (fi, fk) = (((x - w.x0) / w.cell).round(), ((z - w.z0) / w.cell).round());
        (fi >= 0.0 && fk >= 0.0 && (fi as usize) < w.nx && (fk as usize) < w.nz).then(|| fk as usize * w.nx + fi as usize)
    }
    /// The level of the lake or reservoir over (x, z), if its cell is under one (the
    /// cells are coarse: at a shore ask the land cover whether a point is in the water).
    pub fn water_at(&self, x: f64, z: f64) -> Option<f64> {
        let id = self.water.h[self.water_cell(x, z)?] as usize;
        (id != 0).then(|| self.waters[id - 1].level)
    }
    /// The level of the highest lake or reservoir within [`WATER_SHORE`] of (x, z): the
    /// water whose shore a point is on, or that it is in.
    pub fn water_near(&self, x: f64, z: f64) -> Option<f64> {
        let l = self.water_shore[self.water_cell(x, z)?];
        (!l.is_nan()).then_some(l as f64)
    }
    pub fn grid(&self) -> &Grid {
        &self.grid
    }
    pub fn road_count(&self) -> usize {
        self.roads.len()
    }
    pub fn samples(&self, road: usize) -> &[RoadSample] {
        &self.roads[road].samples
    }
    /// Road `road` as a piece of its whole road: the whole road's own number
    /// (`world::road_keys`, the seed of its looks and its roughness), its stations and the
    /// number of this piece's first sample along it. The same road says the same in a whole
    /// scene and in every scene brick, so what is drawn along it by these is the same too.
    pub fn piece(&self, road: usize) -> &crate::format::RoadPiece {
        &self.pieces[road]
    }
    /// The number along the whole road of sample `i` of road `road` (`piece`).
    pub fn sample_no(&self, road: usize, i: usize) -> usize {
        self.pieces[road].first as usize + i
    }
    pub fn road_length(&self, road: usize) -> f64 {
        let s = &self.roads[road].samples;
        s[s.len() - 1].s - s[0].s
    }
    /// Bridges and tunnels of a road.
    /// The retaining walls holding roads at their formation edge beside tunnel portals'
    /// approaches (`Lateral::hold`): masonry from the ground at the foot up to the verge.
    pub fn portal_walls(&self) -> Vec<crate::format::Wall> {
        const THICK: f64 = 0.5;
        let mut out = Vec::new();
        for r in &self.roads {
            for k in 0..2 {
                let sign = if k == 0 { -1.0 } else { 1.0 };
                let mut i = 0;
                while i < r.hold.len() {
                    if !r.hold[i][k] {
                        i += 1;
                        continue;
                    }
                    let j0 = i;
                    while i < r.hold.len() && r.hold[i][k] {
                        i += 1;
                    }
                    if i - j0 < 2 {
                        continue;
                    }
                    let mut w = crate::format::Wall { pts: vec![], foot: vec![], top: vec![], thick: THICK, kind: crate::format::wall::RETAINING };
                    for s in &r.samples[j0..i] {
                        let e = s.hw[k] + s.verge.max(s.kerb[k]);
                        let at = |d: f64| [s.p[0] + sign * d * s.n[0], s.p[1] + sign * d * s.n[1]];
                        let (a, b) = (at(e - 0.05), at(e + THICK + 0.3));
                        let (ya, yb) = (self.height_at(a[0], a[1]), self.height_at(b[0], b[1]));
                        w.pts.push(at(e + 0.5 * THICK));
                        w.top.push(ya.max(yb) + 0.1);
                        w.foot.push(ya.min(yb) - 0.3);
                    }
                    // (none where the road and the track lie level: the ground just meets)
                    if w.top.iter().zip(&w.foot).any(|(t, f)| t - f > 0.9) {
                        out.push(w);
                    }
                }
            }
        }
        out
    }

    /// The retaining walls carried on past a road's walls (`flags::WALL_*`) where its cut
    /// is still held (`Lateral::wallw` > 0): through the short gaps between two walls
    /// (`WALL_BRIDGE`), and beyond a wall's ends over `WALL_TAPER` m, the top stepping
    /// down with the cut's held part (`wallw`) until less than 0.3 m stands above the
    /// verge. On the same line as the baker's road walls (0.4 m thick, its face
    /// at the formation edge); broken where another road's formation comes within 2 m.
    pub fn taper_walls(&self) -> Vec<crate::format::Wall> {
        const THICK: f64 = 0.4;
        const LOW: f64 = 0.3;
        let mut out = Vec::new();
        for (ri, r) in self.roads.iter().enumerate() {
            if r.street {
                continue;
            }
            let ss = &r.samples;
            let n = ss.len();
            let open = |i: usize| ss[i].flags & flags::CLOSED == 0 && r.gap_at(ss[i].s).is_none() && !r.gaps.iter().any(|g| ss[i].s > g.s[0] - 1.0 && ss[i].s < g.s[1] + 1.0);
            for k in 0..2 {
                let sign = if k == 0 { -1.0 } else { 1.0 };
                let flag = if k == 0 { flags::WALL_LEFT } else { flags::WALL_RIGHT };
                let walled = |i: usize| ss[i].flags & flag != 0;
                // One point of the wall at sample i: (position, foot, top), or None where
                // another road is near.
                let point = |i: usize| {
                    let s = &ss[i];
                    let e = s.hw[k] + s.verge;
                    let at = |d: f64| [s.p[0] + sign * d * s.n[0], s.p[1] + sign * d * s.n[1]];
                    let p = at(e + 0.5 * THICK);
                    if self.hits(p[0], p[1]).iter().flatten().any(|h| h.road != ri && h.beyond == 0.0 && h.d.abs() < h.lat.formation(h.d) + 2.0) {
                        return None;
                    }
                    let ye = self.design_y(ri, s.s, sign * e);
                    // (the road walls' top, scaled down
                    // with the cut's held part)
                    let b = at(e + 2.7);
                    let full = (self.natural(b[0], b[1]) + 0.3).clamp(ye + 1.0, ye + 8.0);
                    let w = if walled(i) { 1.0 } else { r.wallw[i][k] as f64 };
                    Some((p, ye - 0.3, ye + w * (full - ye), ye))
                };
                let mut i = 0;
                while i < n {
                    if walled(i) || r.wallw[i][k] <= 0.0 || !open(i) {
                        i += 1;
                        continue;
                    }
                    let mut j = i;
                    while j < n && !walled(j) && r.wallw[j][k] > 0.0 && open(j) {
                        j += 1;
                    }
                    // (from the wall's end before, to the next wall's start after)
                    let (a, b) = (if i > 0 && walled(i - 1) { i - 1 } else { i }, if j < n && walled(j) { j + 1 } else { j });
                    let (wa, wb) = (a < i, b > j);
                    let pts: Vec<Option<([f64; 2], f64, f64, f64)>> = (a..b).map(point).collect();
                    // Trim the free ends to where the wall still stands out of the ground.
                    let high = |q: &Option<([f64; 2], f64, f64, f64)>| q.is_some_and(|q| q.2 - q.3 >= LOW);
                    let lo = if wa { 0 } else { pts.iter().position(high).unwrap_or(pts.len()) };
                    let hi = if wb { pts.len() } else { pts.iter().rposition(high).map_or(0, |x| x + 1) };
                    let mut w = crate::format::Wall { pts: vec![], foot: vec![], top: vec![], thick: THICK, kind: crate::format::wall::RETAINING };
                    let mut flush = |w: &mut crate::format::Wall| {
                        if w.pts.len() >= 2 {
                            out.push(std::mem::replace(w, crate::format::Wall { pts: vec![], foot: vec![], top: vec![], thick: THICK, kind: crate::format::wall::RETAINING }));
                        } else {
                            *w = crate::format::Wall { pts: vec![], foot: vec![], top: vec![], thick: THICK, kind: crate::format::wall::RETAINING };
                        }
                    };
                    for q in pts.iter().take(hi).skip(lo) {
                        match q {
                            Some((p, foot, top, ye)) => {
                                w.pts.push(*p);
                                w.foot.push(*foot);
                                w.top.push(top.max(ye + LOW));
                            }
                            None => flush(&mut w),
                        }
                    }
                    flush(&mut w);
                    i = j;
                }
            }
        }
        out
    }

    /// The bridge group (`Scene::bridge_groups`) structure `index` belongs to, if any.
    pub fn bridge_group(&self, index: usize) -> Option<usize> {
        self.bridge_group.get(index).filter(|&&g| g != u32::MAX).map(|&g| g as usize)
    }

    pub fn gaps(&self, road: usize) -> &[Gap] {
        &self.roads[road].gaps
    }
    pub fn patches(&self) -> impl Iterator<Item = &Patch> {
        self.patches.iter().map(|p| &*p.p)
    }

    /// Natural ground as the finest terrain mesh draws it: the 2 m grid (bilinear) taken at
    /// the nodes of a `MESH_CELL` lattice anchored at world (0, 0), planar over the two
    /// triangles of each cell (split along its diagonal from (i, k) to (i + 1, k + 1), as
    /// the game's terrain mesh). The grid's own nodes are not on that lattice, so bilinear
    /// between them is a different surface (up to a few decimetres on rough ground, metres
    /// on cliffs): what the tyres felt was not what was drawn.
    #[inline]
    pub fn natural(&self, x: f64, z: f64) -> f64 {
        let (fx, fz) = (x / MESH_CELL, z / MESH_CELL);
        let (i, k) = (fx.floor(), fz.floor());
        let (u, v) = (fx - i, fz - k);
        let (x0, z0) = (i * MESH_CELL, k * MESH_CELL);
        let h00 = self.grid.sample(x0, z0);
        let h11 = self.grid.sample(x0 + MESH_CELL, z0 + MESH_CELL);
        if u >= v {
            let h10 = self.grid.sample(x0 + MESH_CELL, z0);
            h00 + u * (h10 - h00) + v * (h11 - h10)
        } else {
            let h01 = self.grid.sample(x0, z0 + MESH_CELL);
            h00 + v * (h01 - h00) + u * (h11 - h01)
        }
    }

    pub fn cover_at(&self, x: f64, z: f64) -> Cover {
        self.cover.at(x, z)
    }

    /// Segment and quad parameter at station `s` (clamped).
    #[inline]
    pub fn seg_at(&self, ri: usize, s: f64) -> (usize, f64) {
        let r = &self.roads[ri];
        let n = r.segs.len();
        let s0 = r.samples[0].s;
        let step = (r.samples[n].s - s0) / n as f64;
        let mut i = (((s - s0) / step).floor().max(0.0) as usize).min(n - 1);
        while i > 0 && r.segs[i].s0 > s {
            i -= 1;
        }
        while i + 1 < n && r.segs[i + 1].s0 <= s {
            i += 1;
        }
        let sg = &r.segs[i];
        (i, ((s - sg.s0) / sg.len.max(1e-12)).clamp(0.0, 1.0))
    }

    /// Walk from segment `i` of road `ri` to the quad containing `p`; `limit` drops hits
    /// beyond the embankment reach.
    fn walk(&self, ri: usize, mut i: usize, p: [f64; 2], limit: bool) -> Option<Hit> {
        let r = &self.roads[ri];
        let last = r.segs.len() - 1;
        let mut dir = 0i32;
        let mut t;
        let mut n = 0;
        loop {
            t = r.segs[i].invert_t(p);
            n += 1;
            if n > WALK {
                break;
            }
            if t < 0.0 && i > 0 && dir <= 0 {
                i -= 1;
                dir = -1;
            } else if t > 1.0 && i < last && dir >= 0 {
                i += 1;
                dir = 1;
            } else {
                break;
            }
        }
        // A street's walk stuck between two segments (the point past where the sections of a
        // tight bend cross, seen from the far side of the bend): the segment within 15 that
        // holds the point with the smallest offset, if any.
        if r.street && (t < 0.0 || t > 1.0) && !((t < 0.0 && i == 0) || (t > 1.0 && i == last)) {
            let mut best: Option<(f64, usize, f64)> = None;
            for j in i.saturating_sub(15)..=(i + 15).min(last) {
                let tj = r.segs[j].invert_t(p);
                if (0.0..=1.0).contains(&tj) {
                    let dj = r.segs[j].d_at(p, tj).abs();
                    if best.is_none_or(|b| dj < b.0) {
                        best = Some((dj, j, tj));
                    }
                }
            }
            if let Some((_, j, tj)) = best {
                (i, t) = (j, tj);
            }
        }
        // (in a turn tighter than the road is wide a walk ends on either leg: the nearer one is meant)
        if let Some(&(a, b)) = r.turns.iter().find(|w| i + 15 >= w.0 && i <= w.1 + 15) {
            let off = |j: usize| {
                let tj = r.segs[j].invert_t(p);
                (0.0..=1.0).contains(&tj).then(|| (r.segs[j].d_at(p, tj).abs(), j, tj))
            };
            let sg = &r.segs[i];
            let tc = t.clamp(0.0, 1.0);
            let now = (p[0] - sg.c0[0] - tc * sg.dc[0]).hypot(p[1] - sg.c0[1] - tc * sg.dc[1]);
            if let Some((_, j, tj)) = (a.saturating_sub(15)..=(b + 15).min(last)).filter_map(off).min_by(|x, y| x.0.total_cmp(&y.0)).filter(|x| x.0 < now) {
                (i, t) = (j, tj);
            }
        }
        let seg = &r.segs[i];
        let mut beyond = 0.0;
        let d;
        if t < 0.0 || t > 1.0 {
            let tc = t.clamp(0.0, 1.0);
            let at_end = (t < 0.0 && i == 0) || (t > 1.0 && i == last);
            let c = [seg.c0[0] + tc * seg.dc[0], seg.c0[1] + tc * seg.dc[1]];
            let nn = [seg.n0[0] + tc * seg.dn[0], seg.n0[1] + tc * seg.dn[1]];
            let q = [p[0] - c[0], p[1] - c[1]];
            d = q[0] * nn[0] + q[1] * nn[1];
            if at_end {
                // (An end attached inside another road keeps its embankment cone: the
                // junction patch there replaces the composition anyway, and the cone keeps
                // the ground continuous across the end line.)
                let tng = [nn[1], -nn[0]];
                beyond = (q[0] * tng[0] + q[1] * tng[1]).abs();
            }
            t = tc;
        } else {
            d = seg.d_at(p, t);
        }
        let s = seg.s0 + t * seg.len;
        let raw = (i, t, s);
        let mut hit = Hit { road: ri, seg: i, t, s, d, beyond, lat: Lateral::default(), gap: NO_GAP, raw };
        // Inside a bridge or tunnel: the formation stops at the structure's ends.
        if !r.gaps.is_empty() {
            let mut gi = r.gap_at(s);
            // (a bridge group's member: on the deck between the group's common end lines)
            let between = |e: &([f64; 2], [f64; 2], f64, f64)| {
                let a = (p[0] - e.0[0]) * e.1[0] + (p[1] - e.0[1]) * e.1[1];
                a >= e.2 && a <= e.3
            };
            if let Some(g) = gi {
                if r.group_ends[g].as_ref().is_some_and(|e| !between(e)) {
                    gi = None;
                }
            } else if !r.grouped.is_empty() {
                // (the first such gap in index order, as a scan of all the gaps would find)
                gi = r.grouped.iter().map(|&g| g as usize).find(|&g| r.group_ends[g].as_ref().is_some_and(|e| s > r.gaps[g].s[0] - GROUP_SKEW && s < r.gaps[g].s[1] + GROUP_SKEW && between(e)));
            }
            if let Some(g) = gi {
                let gp = &r.gaps[g];
                let end = if s - gp.s[0] < gp.s[1] - s { gp.s[0] } else { gp.s[1] };
                let (si, st) = self.seg_at(ri, end);
                hit.seg = si;
                hit.t = st;
                hit.s = end;
                hit.beyond = hit.beyond.hypot(s - end);
                hit.gap = g as u16;
            }
        }
        if limit {
            // `lat.formation(d)` and `lat.fade(d).1` of the lateral below, without the rest.
            let side = if d < 0.0 { 0 } else { 1 };
            let (a, b) = (&r.samples[hit.seg], &r.samples[hit.seg + 1]);
            let l = |x: f64, y: f64| x + (y - x) * hit.t;
            let formation = l(a.hw[side], b.hw[side]) + l(a.verge, b.verge).max(l(a.kerb[side], b.kerb[side]));
            let u1 = (l(r.lim[hit.seg][side], r.lim[hit.seg + 1][side]) - formation).max(2.0).min(BLEND1);
            let u = (d.abs() - formation).max(0.0);
            // (hypot(u, 0) = u.)
            let out = if hit.beyond == 0.0 { u } else { u.hypot(hit.beyond) } > u1;
            let on_level = hit.gap != NO_GAP && d.abs() <= r.gaps[hit.gap as usize].half[(d >= 0.0) as usize];
            if out && !on_level {
                return None;
            }
        }
        hit.lat = self.lateral(ri, hit.seg, hit.t);
        Some(hit)
    }

    #[inline]
    fn cell(&self, x: f64, z: f64) -> Option<usize> {
        let fx = (x - self.ix0) / self.icell;
        let fz = (z - self.iz0) / self.icell;
        if fx < 0.0 || fz < 0.0 || fx >= self.inx as f64 || fz >= self.inz as f64 {
            return None;
        }
        Some(fz as usize * self.inx + fx as usize)
    }

    /// Locate (x, z) on every road whose reach covers it (priority order; at most
    /// `MAX_HITS`, None-padded).
    #[inline]
    pub fn hits(&self, x: f64, z: f64) -> [Option<Hit>; MAX_HITS] {
        let mut out = [None; MAX_HITS];
        if let Some(c) = self.cell(x, z) {
            self.hits_in(c, x, z, &mut out);
        }
        out
    }

    /// `hits` in cell `c` into `out` (all None on entry); written in place (a hit is large).
    #[inline]
    fn hits_in(&self, c: usize, x: f64, z: f64, out: &mut [Option<Hit>; MAX_HITS]) {
        let mut k = 0usize;
        let mut prev = u16::MAX;
        for &(ri, seg) in &self.items[self.start[c] as usize..self.start[c + 1] as usize] {
            let h = self.walk(ri as usize, seg as usize, [x, z], true);
            if ri == prev {
                // A second pass of the same street: the nearer comes first, and the other only counts
                // where one of them is a bridge or a tunnel over or under the other.
                if let Some(h) = h {
                    let better = |a: &Hit, b: &Hit| {
                        let u = |q: &Hit| (q.d.abs() - q.lat.formation(q.d)).max(0.0).hypot(q.beyond);
                        u(a) < u(b) || (u(a) == u(b) && a.d.abs() < b.d.abs())
                    };
                    match out[..k].iter().position(|o| o.is_some_and(|o| o.road == ri as usize)).and_then(|j| out[j].map(|o| (j, o))) {
                        Some((j, o)) => {
                            let (first, other) = if better(&h, &o) { (h, o) } else { (o, h) };
                            out[j] = Some(first);
                            if self.crosses(&first, &other, x, z) {
                                out[k] = Some(other);
                                k += 1;
                            }
                        }
                        None => {
                            out[k] = Some(h);
                            k += 1;
                        }
                    }
                }
                continue;
            }
            prev = ri;
            out[k] = h;
            if out[k].is_some() {
                k += 1;
            }
        }
    }

    /// Whether one of two passes of a road near (x, z) is a bridge or a tunnel that holds the point, over
    /// or under the other. (The other need not hold it: the tunnel goes on under the hill beside it.)
    fn crosses(&self, a: &Hit, b: &Hit, x: f64, z: f64) -> bool {
        let y = |h: &Hit| {
            let e = h.lat.formation(h.d);
            self.centre_y(h.road, h.seg, h.t) + h.lat.offset(h.d.clamp(-e, e))
        };
        a.gap != b.gap && [a, b].iter().any(|h| self.level_of(h, x, z, 0.0).is_some()) && (y(a) - y(b)).abs() > OVERLAP_DY
    }

    /// `hits_in` for one road alone: its hit in cell `c`, the nearer of its passes.
    #[inline]
    fn locate_in(&self, c: usize, road: usize, x: f64, z: f64) -> Option<Hit> {
        let mut best: Option<Hit> = None;
        for &(ri, seg) in &self.items[self.start[c] as usize..self.start[c + 1] as usize] {
            if ri as usize != road {
                continue;
            }
            if let Some(h) = self.walk(road, seg as usize, [x, z], true) {
                let u = |q: &Hit| (q.d.abs() - q.lat.formation(q.d)).max(0.0).hypot(q.beyond);
                best = match best {
                    Some(o) if !(u(&h) < u(&o) || (u(&h) == u(&o) && h.d.abs() < o.d.abs())) => Some(o),
                    _ => Some(h),
                };
            }
        }
        best
    }

    /// Locate (x, z) on one road (any distance within its reach).
    pub fn locate(&self, road: usize, x: f64, z: f64) -> Option<Hit> {
        self.hits(x, z).into_iter().flatten().find(|h| h.road == road)
    }

    /// Cross-section parameters at a quad parameter.
    #[inline]
    pub fn lateral(&self, ri: usize, seg: usize, t: f64) -> Lateral {
        let r = &self.roads[ri];
        let (a, b) = (&r.samples[seg], &r.samples[seg + 1]);
        let l = |x: f64, y: f64| x + (y - x) * t;
        Lateral {
            hw: [l(a.hw[0], b.hw[0]), l(a.hw[1], b.hw[1])],
            verge: l(a.verge, b.verge),
            crown: l(a.crown, b.crown),
            slope: l(a.slope, b.slope),
            median: l(a.median, b.median),
            flags: if t < 0.5 { a.flags } else { b.flags },
            pave: [l(a.kerb[0], b.kerb[0]), l(a.kerb[1], b.kerb[1])],
            surf: if t < 0.5 { a.surf } else { b.surf },
            stone: match (a.surf == surf::STONE, b.surf == surf::STONE) {
                (true, true) => 1.0,
                (false, false) => 0.0,
                (true, false) => 1.0 - smoothstep(t),
                (false, true) => smoothstep(t),
            },
            lim: [l(r.lim[seg][0], r.lim[seg + 1][0]), l(r.lim[seg][1], r.lim[seg + 1][1])],
            hold: [l(r.hold[seg][0] as u8 as f64, r.hold[seg + 1][0] as u8 as f64), l(r.hold[seg][1] as u8 as f64, r.hold[seg + 1][1] as u8 as f64)],
            wallw: [l(r.wallw[seg][0] as f64, r.wallw[seg + 1][0] as f64), l(r.wallw[seg][1] as f64, r.wallw[seg + 1][1] as f64)],
        }
    }

    /// Centre-line height (cubic Hermite between sections).
    #[inline]
    pub fn centre_y(&self, ri: usize, seg: usize, t: f64) -> f64 {
        let r = &self.roads[ri];
        let (a, b) = (&r.samples[seg], &r.samples[seg + 1]);
        let h = b.s - a.s;
        let (t2, t3) = (t * t, t * t * t);
        (2.0 * t3 - 3.0 * t2 + 1.0) * a.y + (t3 - 2.0 * t2 + t) * h * a.dy + (-2.0 * t3 + 3.0 * t2) * b.y + (t3 - t2) * h * b.dy
    }

    /// Roughness on a road at (s, d) with lateral `lat` (fades out past the asphalt).
    #[inline]
    fn rough_on(&self, ri: usize, s: f64, d: f64, lat: &Lateral, x: f64, z: f64, rk: f64) -> f64 {
        let k = rk;
        if k == 0.0 {
            return 0.0;
        }
        let w = smoothstep((lat.asphalt(d) + ROUGH_EDGE - d.abs()) / ROUGH_EDGE);
        if w == 0.0 {
            return 0.0;
        }
        // (a stone street: its own waves, and the setts laid along it, `sett_place`)
        let stone = || self.stone_k * self.rough.waves(ri, s, d, x, z) + crate::setts::felt(d, s);
        let r = if lat.stone >= 1.0 {
            stone()
        } else if lat.stone <= 0.0 {
            self.rough.at(ri, s, d, x, z)
        } else {
            let a = self.rough.at(ri, s, d, x, z);
            a + lat.stone * (stone() - a)
        };
        k * w * r
    }

    /// A road's own surface at a hit (its cross-section at the hit's section; inside a
    /// structure: at the clamped end).
    #[inline]
    fn plane(&self, h: &Hit, x: f64, z: f64, rk: f64) -> f64 {
        self.centre_y(h.road, h.seg, h.t) + h.lat.offset(h.d) + self.rough_on(h.road, h.s, h.d, &h.lat, x, z, rk)
    }

    /// The level surface (deck / tunnel floor) at a hit inside a structure, if within its
    /// half widths.
    #[inline]
    fn level_of(&self, h: &Hit, x: f64, z: f64, rk: f64) -> Option<f64> {
        if h.gap == NO_GAP {
            return None;
        }
        let g = &self.roads[h.road].gaps[h.gap as usize];
        if h.d.abs() > g.half[(h.d >= 0.0) as usize] {
            return None;
        }
        let (seg, t, s) = h.raw;
        let lat = self.lateral(h.road, seg, t);
        Some(self.centre_y(h.road, seg, t) + lat.offset(h.d) + self.rough_on(h.road, s, h.d, &lat, x, z, rk))
    }

    /// Point on road `ri` at quad (seg, t) and lateral offset d.
    #[inline]
    pub fn point(&self, ri: usize, seg: usize, t: f64, d: f64) -> [f64; 2] {
        let s = &self.roads[ri].segs[seg];
        [s.c0[0] + t * s.dc[0] + d * (s.n0[0] + t * s.dn[0]), s.c0[1] + t * s.dc[1] + d * (s.n0[1] + t * s.dn[1])]
    }

    /// Road `h.road`'s embankment applied over the ground height `under`.
    #[inline]
    fn embank(&self, h: &Hit, under: f64) -> f64 {
        let lat = &h.lat;
        let e = lat.formation(h.d);
        let u_lat = (h.d.abs() - e).max(0.0);
        // (hypot(u, 0) = u.)
        let u = if h.beyond == 0.0 { u_lat } else { u_lat.hypot(h.beyond) };
        let (u0, u1) = lat.fade(h.d);
        if u >= u1 {
            return under;
        }
        let de = if u_lat > 0.0 || h.beyond == 0.0 {
            if h.d < 0.0 {
                -e
            } else {
                e
            }
        } else {
            h.d
        };
        let edge = self.centre_y(h.road, h.seg, h.t) + lat.offset(de);
        // Cut faces at retaining walls and tunnel portals are near vertical; so are a
        // street's fills at its retaining walls (the wall holds the street up).
        let street_fill = under < edge && h.beyond == 0.0 && lat.wall(h.d) && self.roads[h.road].street;
        let steep = street_fill
            || (under > edge && ((h.beyond == 0.0 && lat.wall(h.d)) || (h.gap != NO_GAP && self.roads[h.road].gaps[h.gap as usize].kind == StructKind::Tunnel)));
        // (held by a wall: near vertical too, eased in along the road with the hold)
        // (a cut beside a retaining wall's end: the wall goes on with its top stepping down
        // to the ground over `WALL_TAPER` m (`taper_walls`), the cut a vertical face up to
        // its top, `wallw` of the full cut, and the open cut's slope above)
        let taper = if !steep && under > edge && !self.roads[h.road].street { lat.wallw[(h.d >= 0.0) as usize] } else { 0.0 };
        let emb = if taper > 0.0 && u < taper * (under - edge) / WALL_SLOPE {
            edge + WALL_SLOPE * u
        } else {
            let (base, ur, slope) = if taper > 0.0 {
                let cap = taper * (under - edge);
                (edge + cap, u - cap / WALL_SLOPE, EMBANK_SLOPE)
            } else {
                (edge, u, if steep { WALL_SLOPE } else { EMBANK_SLOPE })
            };
            let m = (slope + (WALL_SLOPE - slope) * lat.held(h.d)) * ur;
            if m > 1e-9 {
                base + m * ((under - base) / m).tanh()
            } else {
                base
            }
        };
        emb + (under - emb) * smoothstep((u - u0) / (u1 - u0))
    }

    /// Whether a hit is inside its road's formation (asphalt + verge).
    #[inline]
    fn in_formation(h: &Hit) -> bool {
        h.beyond == 0.0 && h.d.abs() <= h.lat.formation(h.d)
    }

    /// The hit whose surface a point is on (index into `hits`): the first (highest
    /// priority) whose formation holds it, unless the point is on that one's verge and on
    /// another ribbon's asphalt at the same height (ramps side by side, a lane diverging
    /// from another: asphalt wins over a verge).
    #[inline]
    fn owner_of(&self, x: f64, z: f64, hits: &[Option<Hit>; MAX_HITS]) -> Option<usize> {
        let k = hits.iter().position(|h| h.as_ref().is_some_and(Self::in_formation))?;
        let h = hits[k].as_ref().unwrap();
        if h.d.abs() <= h.lat.asphalt(h.d) || self.roads[h.road].street {
            return Some(k);
        }
        let y0 = self.plane(h, x, z, self.roughness_scale());
        let o = hits.iter().position(|o| o.as_ref().is_some_and(|o| o.road != h.road && !self.roads[o.road].street && Self::in_formation(o) && o.d.abs() <= o.lat.asphalt(o.d) && (self.plane(o, x, z, self.roughness_scale()) - y0).abs() < OVERLAP_DY));
        Some(o.unwrap_or(k))
    }

    /// Whether a point on ribbon `h`'s plain verge is also in another (non-street) ribbon's
    /// formation, or within `GORE_GAP` of it, at the same height: the gore between two
    /// lanes, paved (it was paved only where the formations overlapped, and the verges
    /// between two diverging lanes showed as light wedges beside the deck ends at km 11.6).
    #[inline]
    fn paved_gore(&self, h: &Hit, x: f64, z: f64, hits: &[Option<Hit>; MAX_HITS]) -> bool {
        if self.roads[h.road].street || h.lat.pavement(h.d) > 0.0 || h.lat.surf != surf::ASPHALT || h.lat.flags & flags::CLOSED != 0 {
            return false;
        }
        let y0 = self.plane(h, x, z, self.roughness_scale());
        hits.iter().flatten().any(|o| o.road != h.road && !self.roads[o.road].street && o.beyond == 0.0 && o.d.abs() <= o.lat.formation(o.d) + GORE_GAP && o.lat.pavement(o.d) == 0.0 && o.lat.surf == surf::ASPHALT && (self.plane(o, x, z, self.roughness_scale()) - y0).abs() < OVERLAP_DY)
    }

    /// Whether an unpaved point lies on an island enclosed by paving: asphalt (or paint) of a
    /// ribbon, patch or deck within `ISLAND_REACH` m in each of 8 directions, the point
    /// within reach of two ribbons or in a patch (the grass between diverging lanes,
    /// wherever its verge, patch cell, deck cell or ground comes from). For drawing the
    /// gore's grass.
    pub fn enclosed_by_paving(&self, x: f64, z: f64) -> bool {
        const ISLAND_REACH: f64 = 40.0;
        let paved = |x: f64, z: f64| matches!(self.surface(x, z).0, Surface::Asphalt | Surface::Paint);
        // (cheap tests first: beside two ribbons that are not village streets, not paved; a
        // street never bounds a grass gore: in the village the test took any unpaved spot
        // with asphalt somewhere within 40 m all round - the piazza's seams, the strip beside
        // a street, the step between the main road and a street below it - for an island
        // and drew it in grass on the paving)
        let hits = self.hits(x, z);
        let open = |h: &&Hit| !self.roads[h.road].street;
        let two = hits.iter().flatten().filter(open).any(|h| hits.iter().flatten().filter(open).any(|o| o.road != h.road));
        if !two || paved(x, z) {
            return false;
        }
        all_round(x, z, (2.0 * ISLAND_REACH) as usize, paved)
    }

    /// Whether an unpaved point is a hole or a narrow seam in the paving: paving (asphalt,
    /// paint, setts, a pavement or an island's kerb) within `HOLE_REACH` in at least 6 of 8
    /// directions (a spot enclosed by it, or a strip under about 2.3 m wide between two
    /// paved surfaces, e.g. the seams of a piazza paved by several streets' ribbons and
    /// patches, the strip between the main road and a street beside it), and not a gore
    /// island between two open ribbons (`enclosed_by_paving`, drawn as grass). A block's
    /// corner at a junction has paving in 5 directions at most. Rendering only: such spots
    /// are drawn paved (they showed grass or the verge's tan in the middle of the asphalt).
    pub fn paving_hole(&self, x: f64, z: f64) -> bool {
        const HOLE_REACH: f64 = 6.0;
        const HOLE_SPAN: f64 = 3.0;
        const HOLE_STEP: f64 = 0.25;
        let paving = |x: f64, z: f64| matches!(self.surface(x, z).0, Surface::Asphalt | Surface::Paint | Surface::Stone | Surface::Pavement | Surface::Island);
        if self.formation_gap(x, z) > 0.5 * HOLE_REACH || paving(x, z) {
            return false;
        }
        // (cheap test first: no two opposite ways with paving within the span between them, no
        // hole)
        let first = |k: usize, n: usize| {
            let a = k as f64 * std::f64::consts::FRAC_PI_4;
            let (dx, dz) = (a.cos(), a.sin());
            (1..=n).find(|&j| paving(x + HOLE_STEP * j as f64 * dx, z + HOLE_STEP * j as f64 * dz))
        };
        const SPAN: usize = (HOLE_SPAN / HOLE_STEP) as usize;
        if !(0..4).any(|k| first(k, SPAN - 1).is_some_and(|n| first(k + 4, SPAN - n).is_some())) {
            return false;
        }
        // Distance to the paving in each of 8 directions (none within reach: infinite) and
        // the paving's height there.
        let mut r = [f64::INFINITY; 8];
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        let mut miss = 0;
        for (k, rk) in r.iter_mut().enumerate() {
            let a = k as f64 * std::f64::consts::FRAC_PI_4;
            let (dx, dz) = (a.cos(), a.sin());
            for j in 1..=(HOLE_REACH / HOLE_STEP) as usize {
                let d = HOLE_STEP * j as f64;
                let (px, pz) = (x + d * dx, z + d * dz);
                if paving(px, pz) {
                    *rk = d;
                    let y = self.height_at(px, pz);
                    (lo, hi) = (lo.min(y), hi.max(y));
                    break;
                }
            }
            if rk.is_infinite() {
                miss += 1;
                if miss > 2 {
                    return false;
                }
            }
        }
        // (a hole or a seam: narrow across in some direction, about level with the paving
        // round it - not a block between two carriageways, nor a steep bank between two
        // streets on different levels, nor ground rising or sinking beside the paving)
        let span = (0..4).map(|k| r[k] + r[k + 4]).fold(f64::INFINITY, f64::min);
        let y = self.ground_at(x, z);
        span <= HOLE_SPAN && hi - lo <= 0.6 * span + 0.3 && y > lo - 0.5 && y < hi + 0.5 && !self.enclosed_by_paving(x, z)
    }

    /// Where ribbon `road`'s plain verge near (x, z) is paved as a gore (`paved_gore`, which
    /// also covers another ribbon's asphalt): the boundary of that paved part as a straight
    /// line through the neighbourhood, `[a, b, c]` with `a x + b z + c <= 0` on the paved
    /// side: the other ribbon's formation edge pushed out by `GORE_GAP`. None where no
    /// other ribbon qualifies within a few metres. Lets the drawn verge split exactly where
    /// the surface the tyres feel changes (a whole quad coloured by its centre showed the
    /// gore's edge as 0.5-1 m stair steps at km 11.6).
    pub fn gore_half_plane(&self, road: usize, x: f64, z: f64) -> Option<[f64; 3]> {
        let c = self.cell(x, z)?;
        let mut hits = [None; MAX_HITS];
        self.hits_in(c, x, z, &mut hits);
        let h = hits.iter().flatten().find(|h| h.road == road && h.beyond == 0.0)?;
        if self.roads[road].street || h.lat.pavement(h.d) > 0.0 || h.lat.surf != surf::ASPHALT || h.lat.flags & flags::CLOSED != 0 {
            return None;
        }
        let y0 = self.plane(h, x, z, self.roughness_scale());
        let o = hits
            .iter()
            .flatten()
            .filter(|o| o.road != road && !self.roads[o.road].street && o.beyond == 0.0 && o.d.abs() <= o.lat.formation(o.d) + GORE_GAP + 4.0 && o.lat.pavement(o.d) == 0.0 && o.lat.surf == surf::ASPHALT && (self.plane(o, x, z, self.roughness_scale()) - y0).abs() < OVERLAP_DY)
            .min_by(|a, b| (a.d.abs() - a.lat.formation(a.d)).total_cmp(&(b.d.abs() - b.lat.formation(b.d))))?;
        let side = if o.d < 0.0 { -1.0 } else { 1.0 };
        let e = side * (o.lat.formation(o.d) + GORE_GAP);
        let q = self.point(o.road, o.seg, o.t, e);
        let q2 = self.point(o.road, o.seg, o.t, e + side);
        let (nx, nz) = (q2[0] - q[0], q2[1] - q[1]);
        let l = nx.hypot(nz);
        if l < 1e-9 {
            return None;
        }
        let n = [nx / l, nz / l];
        Some([n[0], n[1], -(q[0] * n[0] + q[1] * n[1])])
    }

    /// Whether (x, z), off every ribbon's carriageway, belongs to the grass of an island
    /// between ribbons: between two (non-street, open) ribbons at one height (within reach
    /// of both formations, their centre lines on opposite sides of the point) and enclosed by
    /// paving (as `enclosed_by_paving`). Unlike that test it also takes the paved gore and a
    /// group deck's paved strip between two members: the island is drawn as grass right up
    /// to the asphalt edges, to the point where they meet (the paved gore's ragged end and the
    /// deck's asphalt cells cut a notch into the km 11.6 island's tip). Drawn only.
    pub fn island_wedge(&self, x: f64, z: f64) -> bool {
        const ISLAND_REACH: f64 = 40.0;
        let hits = self.hits(x, z);
        let mut near: Vec<(Hit, f64)> = Vec::new();
        for h in hits.iter().flatten() {
            // (on a structure the hit's raw section: a group member's ribbon ends at its deck)
            if self.roads[h.road].street || (h.beyond > 0.0 && h.gap == NO_GAP) {
                continue;
            }
            let (seg, t, _) = h.raw;
            let lat = self.lateral(h.road, seg, t);
            if lat.flags & flags::CLOSED != 0 {
                continue;
            }
            if h.d.abs() <= lat.asphalt(h.d) {
                return false;
            }
            if h.d.abs() <= lat.formation(h.d) + GORE_GAP + 1.0 {
                near.push((*h, self.level_of(h, x, z, self.roughness_scale()).unwrap_or_else(|| self.plane(h, x, z, self.roughness_scale()))));
            }
        }
        let between = near.iter().any(|(h, yh)| {
            near.iter().any(|(o, yo)| {
                o.road != h.road && (yh - yo).abs() < 0.8 && {
                    let a = self.point(h.road, h.raw.0, h.raw.1, 0.0);
                    let b = self.point(o.road, o.raw.0, o.raw.1, 0.0);
                    (a[0] - x) * (b[0] - x) + (a[1] - z) * (b[1] - z) < 0.0
                }
            })
        });
        if !between {
            return false;
        }
        let paved = |x: f64, z: f64| matches!(self.surface(x, z).0, Surface::Asphalt | Surface::Paint);
        all_round(x, z, (2.0 * ISLAND_REACH) as usize, paved)
    }

    /// The asphalt edges of the (non-street, open) ribbons near (x, z) at about height `y`
    /// (within 0.8 m; on a structure its level), other than `except`, whose edge passes within
    /// `reach` m of the point: each as a straight line `[a, b, c]` through the neighbourhood,
    /// `a x + b z + c <= 0` on the asphalt side. For cutting drawn cells exactly along the
    /// carriageways' edges. Rendering only.
    pub fn asphalt_edges(&self, x: f64, z: f64, y: f64, except: Option<usize>, reach: f64) -> Vec<[f64; 3]> {
        let hits = self.hits(x, z);
        let mut out: Vec<(usize, [f64; 3])> = Vec::new();
        for h in hits.iter().flatten() {
            if Some(h.road) == except || self.roads[h.road].street || (h.beyond > 0.0 && h.gap == NO_GAP) || out.iter().any(|o| o.0 == h.road) {
                continue;
            }
            let (seg, t, _) = h.raw;
            let lat = self.lateral(h.road, seg, t);
            if lat.flags & flags::CLOSED != 0 || (h.d.abs() - lat.asphalt(h.d)).abs() > reach {
                continue;
            }
            let yh = self.level_of(h, x, z, self.roughness_scale()).unwrap_or_else(|| self.plane(h, x, z, self.roughness_scale()));
            if (yh - y).abs() > 0.8 {
                continue;
            }
            let side = if h.d < 0.0 { -1.0 } else { 1.0 };
            let e = side * lat.asphalt(h.d);
            let q = self.point(h.road, seg, t, e);
            let q2 = self.point(h.road, seg, t, e + side);
            let (nx, nz) = (q2[0] - q[0], q2[1] - q[1]);
            let l = nx.hypot(nz);
            if l < 1e-9 {
                continue;
            }
            let n = [nx / l, nz / l];
            out.push((h.road, [n[0], n[1], -(q[0] * n[0] + q[1] * n[1])]));
        }
        out.into_iter().map(|o| o.1).collect()
    }

    /// The surface where ribbon `hits[k]` (the first formation holding the point, not a
    /// street) overlaps other ribbons' formations at nearly its height (lanes diverging
    /// from each other, the fans of lanes beside a node or a deck): their planes blended,
    /// each weighing in over `SHARE_EDGE` inside its formation edge and over `SHARE_END`
    /// before its ends, so no ribbon's edge or end is a step in the surface driven and
    /// drawn (before: the first formation's surface alone, and where the baker could not
    /// make overlapping ribbons agree exactly, steps of up to 0.15 m per 0.25 m at their
    /// formation edges, e.g. at km 11.6). On the route's (road 0's) asphalt the route alone.
    #[inline]
    fn shared_plane(&self, k: usize, x: f64, z: f64, hits: &[Option<Hit>; MAX_HITS], rk: f64) -> f64 {
        let h = hits[k].as_ref().unwrap();
        let y0 = self.plane(h, x, z, rk);
        if hits[k + 1..].iter().all(|o| o.as_ref().is_none_or(|o| !Self::in_formation(o))) {
            return y0;
        }
        let route = hits.iter().flatten().find(|o| o.road == 0 && Self::in_formation(o));
        let route_w = route.map_or(1.0, |r| smoothstep((r.d.abs() - r.lat.asphalt(r.d)) / SHARE_EDGE));
        let weight = |o: &Hit| {
            // (the whole road's length: a world tile's piece is weighed as its road)
            let len = self.roads[o.road].len;
            let e = smoothstep((o.lat.formation(o.d) - o.d.abs()) / SHARE_EDGE) * smoothstep(o.s.min(len - o.s) / SHARE_END);
            1e-3 + e * if o.road == 0 { 1.0 } else { route_w }
        };
        // (candidates: within SHARE_DY of the first formation's surface; then the mean of
        // them, and again with each faded out from SHARE_DY / 2 to SHARE_DY away from
        // that mean: a ribbon passing over or under, or one that does not agree at all,
        // has no say, and none switches in or out abruptly)
        let mut c = [(0.0f64, 0.0f64); MAX_HITS];
        let mut n = 0;
        for o in hits.iter().flatten() {
            if self.roads[o.road].street || !Self::in_formation(o) {
                continue;
            }
            let y = if o.road == h.road { y0 } else { self.plane(o, x, z, rk) };
            if (y - y0).abs() < SHARE_DY {
                c[n] = (y, weight(o) * (1.0 - smoothstep(((y - y0).abs() - 0.5 * SHARE_DY) / (0.5 * SHARE_DY))));
                n += 1;
            }
        }
        let mean = |m: Option<f64>| {
            let (mut sw, mut sy) = (0.0, 0.0);
            for &(y, w) in &c[..n] {
                let w = w * m.map_or(1.0, |m| 1.0 - smoothstep(((y - m).abs() - 0.5 * SHARE_DY) / (0.5 * SHARE_DY)));
                sw += w;
                sy += w * y;
            }
            if sw > 0.0 { sy / sw } else { y0 }
        };
        let m1 = mean(None);
        mean(Some(mean(Some(m1))))
    }

    /// The ribbon composition (no patches, no levels): owner road's surface or the natural
    /// ground, with the embankments.
    fn procedural(&self, x: f64, z: f64, hits: &[Option<Hit>; MAX_HITS], rk: f64) -> f64 {
        // (the first formation's surface: the heights of ribbons overlapping each other
        // are made to agree by the baker; `owner_of` decides what is drawn and driven on)
        let own = hits.iter().position(|h| h.as_ref().is_some_and(Self::in_formation));
        let (mut h, upto) = match own {
            // (A street's formation is its own surface: the embankments of the roads above
            // it in priority stop at its edge; a street running beside the route at another
            // height is not lifted or lowered by the route's embankment.)
            Some(k) if self.roads[hits[k].as_ref().unwrap().road].street => return self.plane(hits[k].as_ref().unwrap(), x, z, rk),
            Some(k) => (self.shared_plane(k, x, z, hits, rk), k),
            None => (self.natural(x, z), MAX_HITS),
        };
        let own_y = h;
        // Embankments of the roads above (higher priority) in reverse priority order.
        let street_pass = upto == MAX_HITS && hits.iter().flatten().any(|x| self.roads[x.road].street);
        for k in (0..upto).rev() {
            if let Some(hit) = &hits[k] {
                if street_pass && self.roads[hit.road].street {
                    continue;
                }
                let e = self.embank(hit, h);
                // (on a lower ribbon's formation at nearly this one's height, just past this
                // one's formation edge: the lanes overlap, the surface is the blended one
                // (`shared_plane`) and this verge's drop no dip in it; eased back to the full
                // embankment over SHARE_EDGE beyond the edge and from SHARE_DY / 2 to
                // SHARE_DY apart)
                let f = if upto < MAX_HITS && !self.roads[hit.road].street {
                    let u = smoothstep((hit.d.abs() - hit.lat.formation(hit.d)).max(0.0).hypot(hit.beyond) / SHARE_EDGE);
                    let g = smoothstep(((self.plane(hit, x, z, rk) - h).abs() - 0.5 * SHARE_DY) / (0.5 * SHARE_DY));
                    1.0 - (1.0 - u) * (1.0 - g)
                } else {
                    1.0
                };
                // (a road's asphalt keeps its own surface under or over another road's bank: the
                // bank ends within its verge, where a wall holds it)
                let f = match own {
                    Some(k) => {
                        let o = hits[k].as_ref().unwrap();
                        let (a, e) = (o.lat.asphalt(o.d), o.lat.formation(o.d));
                        let verge = smoothstep((o.d.abs() - a) / (e - a).max(1e-6));
                        let apart = smoothstep(((self.plane(hit, x, z, rk) - own_y).abs() - 0.5 * SHARE_DY) / (0.5 * SHARE_DY));
                        f * (1.0 - (1.0 - verge) * apart)
                    }
                    None => f,
                };
                h += f * (e - h);
            }
        }
        // Near a village street (outside every formation): its embankment last, on top,
        // weighted by distance against every other road's edge (u_other^4 / (u_street^4 +
        // u_other^4), an edge's distance stretched to infinity where its embankment fades
        // out), so the street's edge wins next to it, the other edges next to them, and the
        // ground between is one continuous slope. (In priority order alone, a route's fill
        // or cut slope a few metres away stood over or under the street's edge: a step the
        // terrain mesh showed as shards.) Streets are left out of the priority pass above.
        if street_pass {
            let reach = |x: &Hit| {
                let u = (x.d.abs() - x.lat.formation(x.d)).max(0.0).hypot(x.beyond);
                let (u0, u1) = x.lat.fade(x.d);
                let f = 1.0 - smoothstep((u - u0) / (u1 - u0));
                if f <= 1e-9 {
                    f64::INFINITY
                } else {
                    u / f
                }
            };
            for (k, hs) in hits.iter().enumerate() {
                let Some(hs) = hs else { continue };
                if !self.roads[hs.road].street {
                    continue;
                }
                let us = reach(hs);
                if !us.is_finite() {
                    continue;
                }
                let uo = hits.iter().enumerate().filter(|(j, _)| *j != k).filter_map(|(_, x)| x.as_ref().map(reach)).fold(f64::INFINITY, f64::min);
                let w = if uo.is_finite() { uo.powi(4) / (us.powi(4) + uo.powi(4) + 1e-12) } else { 1.0 };
                h += w * (self.embank(hs, h) - h);
            }
        }
        h
    }

    /// Where (x, z) lies by the retaining walls through patch `pi` (`CutWall`): the nearest
    /// within `WALL_CUT` of its line where the patch's surface either side of it differs by
    /// 0.15 m or more (the weight rising to 1 by 0.35 m), or `None`. Not on a ribbon's
    /// asphalt (faded out from 0.2 m outside its edge to 0.3 m inside): the carriageway
    /// keeps its own surface, which a wall beside it does not cross (where two walls meet
    /// near a street's edge the nearer one changes, a step along the street).
    pub fn wall_cut(&self, pi: usize, x: f64, z: f64) -> Option<WallCut> {
        let pr = &self.patches[pi];
        let mut best: Option<WallCut> = None;
        let all;
        let segs: &[(u32, u32)] = match pr.cut_grid.query(x, z) {
            Some(v) => v,
            None => {
                all = pr.cuts.iter().enumerate().flat_map(|(wi, cw)| (0..cw.pts.len() - 1).map(move |i| (wi as u32, i as u32))).collect::<Vec<_>>();
                &all
            }
        };
        for &(wi, i) in segs {
            let (cw, i) = (&pr.cuts[wi as usize], i as usize);
            if x < cw.bb[0] || x > cw.bb[1] || z < cw.bb[2] || z > cw.bb[3] {
                continue;
            }
            let n = cw.pts.len();
            let total = cw.cum[n - 1];
            // (outside the segment's grown box: farther than `WALL_CUT`, as below)
            let sb = &cw.seg_bb[i];
            if x < sb[0] || x > sb[1] || z < sb[2] || z > sb[3] {
                continue;
            }
            let (a, b) = (cw.pts[i], cw.pts[i + 1]);
            let l = cw.cum[i + 1] - cw.cum[i];
            if l < 1e-9 {
                continue;
            }
            let e = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            let u = (x - a[0]) * e[0] + (z - a[1]) * e[1];
            let uc = u.clamp(0.0, l);
            let c = [a[0] + e[0] * uc, a[1] + e[1] * uc];
            let d = (x - c[0]).hypot(z - c[1]);
            if d >= WALL_CUT || best.is_some_and(|bc| d >= bc.d) {
                continue;
            }
            // (past the wall's own ends: none; inside, faded in from them)
            if (i == 0 && u < 0.0) || (i + 2 == n && u > l) {
                continue;
            }
            let along = cw.cum[i] + uc;
            let nr = [-e[1], e[0]];
            let out = if d > 1e-9 {
                [(x - c[0]) / d, (z - c[1]) / d]
            } else {
                nr
            };
            let w = smoothstep(if cw.free[0] { along } else { f64::INFINITY }.min(if cw.free[1] { total - along } else { f64::INFINITY }) / WALL_CUT_END);
            best = Some(WallCut { at: c, out, d, w, n: nr });
        }
        let mut bc = best?;
        for h in self.hits(x, z).iter().flatten() {
            if h.beyond == 0.0 && h.gap == NO_GAP {
                // (How far past the asphalt's nearer edge, negative on it: continuous across
                // the centre line where the two halves differ, as on a lane shifted off a
                // facade: Via Pierre's left half is 0.2 m.)
                let out = -(h.d + h.lat.hw[0]).min(h.lat.hw[1] - h.d);
                bc.w *= smoothstep((out + 0.3) / 0.5);
            }
        }
        if bc.w <= 0.0 {
            return None;
        }
        let p = &pr.p;
        let side = |k: f64| p.sample(&p.h, bc.at[0] + k * WALL_CUT * bc.n[0], bc.at[1] + k * WALL_CUT * bc.n[1]);
        bc.w *= smoothstep(((side(1.0) - side(-1.0)).abs() - 0.15) / 0.2);
        (bc.w > 0.0).then_some(bc)
    }

    /// The patch raster's height at (x, z), by a retaining wall through the patch its own
    /// side's: read `WALL_CUT` m out from the wall's line (`wall_cut`), so the surface
    /// meets the wall's face level on both sides (the step is inside the wall).
    /// `at` is the point on the raster (`Patch::locate`).
    #[inline]
    fn patch_h_at(&self, pi: usize, x: f64, z: f64, at: (usize, usize, f64, f64)) -> f64 {
        let p = &self.patches[pi].p;
        if !self.patches[pi].cuts.is_empty() {
            if let Some(c) = self.wall_cut(pi, x, z) {
                let k = c.w * (WALL_CUT - c.d);
                return p.sample(&p.h, x + k * c.out[0], z + k * c.out[1]);
            }
        }
        p.sample_at(&p.h, at)
    }

    /// Patch surface at (x, z): baked height, kerbs of raised islands, roughness on the
    /// paved area.
    fn patch_height(&self, pi: usize, x: f64, z: f64, rk: f64, hits: Option<&[Option<Hit>; MAX_HITS]>) -> f64 {
        let pr = &self.patches[pi];
        let p = &pr.p;
        // (the point's cell of the raster, worked out once for all that is read there)
        let at = p.locate(x, z);
        let mut h = self.patch_h_at(pi, x, z, at);
        let sdf = p.sample_at(&p.sdf, at);
        if sdf > 0.0 && !p.kerb.is_empty() {
            let kb = p.sample_at(&p.kerb, at);
            if kb > 0.0 {
                h += kb * smoothstep(sdf / KERB_CHAMFER);
            }
        }
        let k = rk;
        if k > 0.0 && sdf < ROUGH_EDGE {
            let mut r = self.rough.texture(x, z);
            if pr.stone {
                // (setts on the patch: a street's own or a square's, as `sett_lay` says)
                let lay = self.patch_felt(pi, x, z, at, hits);
                if let Some((w, felt)) = lay {
                    let stone = self.stone_k * r + felt;
                    r = if w >= 1.0 { stone } else { r + w * (stone - r) };
                }
            }
            h += k * smoothstep((ROUGH_EDGE - sdf) / ROUGH_EDGE) * r;
        }
        h + self.island_kerb(pi, x, z)
    }

    /// Whether (x, z) is on the top of one of patch `pi`'s raised islands (inside its
    /// outline).
    fn on_raised_island(&self, pi: usize, x: f64, z: f64) -> bool {
        self.patches[pi].island_index.query(x, z).iter().any(|&ii| {
            let isl = &self.islands[ii as usize];
            isl.kerb > 0.0 && isl.kerb_inset(x, z).is_some_and(|u| u > 0.0)
        })
    }

    /// The rise of patch `pi`'s raised islands at (x, z) (their kerbs).
    fn island_kerb(&self, pi: usize, x: f64, z: f64) -> f64 {
        let mut h = 0.0;
        for &ii in self.patches[pi].island_index.query(x, z) {
            let isl = &self.islands[ii as usize];
            if isl.kerb > 0.0 {
                if let Some(u) = isl.kerb_inset(x, z) {
                    if u > 0.0 {
                        h += isl.kerb * smoothstep(u / KERB_EDGE);
                    }
                }
            }
        }
        h
    }

    #[inline]
    fn patch_at(&self, c: usize, x: f64, z: f64) -> Option<usize> {
        // (an island or a kerb across the border of two patches: each part from the patch
        // whose rectangle holds it)
        [self.cell_patch[c], self.cell_patch2[c]]
            .into_iter()
            .find(|&pi| pi != NO_PATCH && self.patches[pi as usize].p.contains(x, z))
            .map(|pi| pi as usize)
    }

    /// The base level (ground and roads, no decks or tunnel floors) and the hits.
    #[inline]
    fn base(&self, x: f64, z: f64, rk: f64) -> (f64, [Option<Hit>; MAX_HITS]) {
        let hits = self.hits(x, z);
        let Some(c) = self.cell(x, z) else { return (self.xing_clip(self.natural(x, z), x, z, &[]), hits) };
        (self.base_in(self.patch_at(c, x, z), x, z, &hits, rk), hits)
    }

    /// `base` in a cell, given its junction patch at (x, z) (`patch_at`) and the hits.
    #[inline]
    fn base_in(&self, patch: Option<usize>, x: f64, z: f64, hits: &[Option<Hit>; MAX_HITS], rk: f64) -> f64 {
        let mut b = if let Some(pi) = patch {
            let p = &self.patches[pi].p;
            let hp = self.patch_height(pi, x, z, rk, Some(hits));
            let ins = p.inset(x, z);
            if ins >= p.blend {
                hp
            } else {
                // (an island reaching into the patch's border keeps its whole kerb there)
                let k = self.island_kerb(pi, x, z);
                let hq = self.procedural(x, z, hits, rk);
                hq + (hp - k - hq) * smoothstep(ins / p.blend) + k
            }
        } else {
            self.procedural(x, z, hits, rk)
        };
        for h in hits.iter().flatten() {
            if let Some(l) = self.level_of(h, x, z, rk) {
                b = self.clear(h, b, l);
            }
        }
        self.xing_clip(b, x, z, hits)
    }

    /// The ground kept clear of a structure's level `l`: at least the bore height above a
    /// tunnel floor (the portal face is vertical), at least the deck depth below a bridge
    /// deck (the abutment face is vertical).
    #[inline]
    fn clear(&self, h: &Hit, base: f64, l: f64) -> f64 {
        let g = &self.roads[h.road].gaps[h.gap as usize];
        match g.kind {
            StructKind::Tunnel => base.max(l + g.height + 0.5),
            _ => base.min(l - DECK),
        }
    }

    /// The ground level only (no bridge decks, no tunnel floors): what the terrain mesh
    /// shows.
    pub fn ground_at(&self, x: f64, z: f64) -> f64 {
        self.base(x, z, self.roughness_scale()).0
    }

    /// `ground_at` with the road roughness at scale `rk` (0: the roughness-free model, as
    /// the ground set is built from).
    pub(crate) fn ground_at_with(&self, x: f64, z: f64, rk: f64) -> f64 {
        self.base(x, z, rk).0
    }

    /// Height of the level a point at height `y` belongs to (see the module notes): the
    /// ground (with the earth drawn behind walls that hold ground, `backfill`), a deck or a
    /// tunnel floor.
    ///
    /// The ground set's highest ground at or under `y + LEVEL_MARGIN` is a level like the
    /// others: the higher of it and the level picked (the bed over the valley on a rail
    /// bridge, the rails standing proud of a road's deck at a level crossing on a culvert;
    /// not the bed over a road under a rail bridge, nor over a tunnel).
    ///
    /// The earth behind walls (`Part::Fill`, `Part::WallTop`) keeps its own rule: where the
    /// level picked is the ground, the higher of the two, whatever its height.
    #[inline]
    pub fn level_height(&self, x: f64, z: f64, y: f64) -> f64 {
        let (top, fill) = self.ground.tops(self, x, z, y + LEVEL_MARGIN);
        let model = self.level_with(x, z, y, fill);
        match top {
            Some((g, _)) => model.max(g),
            None => model,
        }
    }

    /// `level_height` without the ground set (`ground`): the model's own level, with the
    /// earth behind walls.
    #[inline]
    pub fn level_height_model(&self, x: f64, z: f64, y: f64) -> f64 {
        self.level_with(x, z, y, self.ground.fill_at(self, x, z))
    }

    /// `level_height` without the earth behind walls (`backfill`, which is made against it).
    pub fn level_height_bare(&self, x: f64, z: f64, y: f64) -> f64 {
        self.level_with(x, z, y, None)
    }

    /// `level_height_bare` with the road roughness at scale `rk`.
    pub(crate) fn level_height_bare_with(&self, x: f64, z: f64, y: f64, rk: f64) -> f64 {
        self.level_with_rk(x, z, y, None, rk)
    }

    /// `level_height` with the earth behind walls at `fill` (if any) taken as ground: where
    /// the level picked is the ground, the higher of the two. (Not before the pick: a point
    /// under the earth's surface is in it, not in a tunnel bored under the hill beneath.)
    #[inline]
    fn level_with(&self, x: f64, z: f64, y: f64, fill: Option<f64>) -> f64 {
        self.level_with_rk(x, z, y, fill, self.roughness_scale())
    }

    /// `level_with` with the road roughness at scale `rk`.
    #[inline]
    fn level_with_rk(&self, x: f64, z: f64, y: f64, fill: Option<f64>, rk: f64) -> f64 {
        let up = |g: f64| match fill {
            Some(f) => g.max(f),
            None => g,
        };
        // Outside the index: no road, no patch.
        let Some(c) = self.cell(x, z) else { return up(self.xing_clip(self.natural(x, z), x, z, &[])) };
        let (a, b) = (self.start[c] as usize, self.start[c + 1] as usize);
        // Inside a junction patch's core: the baked surface alone, where no road near has a
        // bridge or a tunnel that may pass over or under it.
        let patch = self.patch_at(c, x, z);
        if let Some(pi) = patch {
            let p = &self.patches[pi].p;
            if p.inset(x, z) >= p.blend && !self.items[a..b].iter().any(|i| self.roads[i.0 as usize].gap_near(i.1 as usize)) {
                return up(self.patch_height(pi, x, z, rk, None));
            }
        }
        // Fast path: one ribbon in reach, no junction patch (most of a road).
        if self.cell_patch[c] == NO_PATCH && b - a <= 1 {
            if a == b {
                return up(self.xing_clip(self.natural(x, z), x, z, &[]));
            }
            let (ri, seg) = self.items[a];
            let Some(h) = self.walk(ri as usize, seg as usize, [x, z], true) else { return up(self.xing_clip(self.natural(x, z), x, z, &[])) };
            return self.single(&h, x, z, y, fill, rk);
        }
        let mut hits = [None; MAX_HITS];
        self.hits_in(c, x, z, &mut hits);
        // At most one road in reach and no patch here: the same as the fast path.
        if patch.is_none() && hits[1].is_none() {
            return match &hits[0] {
                Some(h) => self.single(h, x, z, y, fill, rk),
                None => up(self.xing_clip(self.natural(x, z), x, z, &[])),
            };
        }
        // (the same alone, where none of them does)
        if let Some(pi) = patch.filter(|&pi| self.patches[pi].p.inset(x, z) >= self.patches[pi].p.blend) {
            if hits.iter().flatten().all(|h| self.level_of(h, x, z, rk).is_none()) {
                return up(self.patch_height(pi, x, z, rk, None));
            }
        }
        let base = self.base_in(patch, x, z, &hits, rk);
        let mut best = base;
        for h in hits.iter().flatten() {
            if let Some(l) = self.level_of(h, x, z, rk) {
                best = pick(best, l, y);
            }
        }
        if best == base {
            up(best)
        } else {
            best
        }
    }

    /// `level_height` where `h` is the only hit and there is no junction patch (`base_in`
    /// and the level pick reduced to one road).
    #[inline]
    fn single(&self, h: &Hit, x: f64, z: f64, y: f64, fill: Option<f64>, rk: f64) -> f64 {
        let base = if Self::in_formation(h) { self.plane(h, x, z, rk) } else { self.embank(h, self.natural(x, z)) };
        let base = self.xing_clip(base, x, z, std::slice::from_ref(&Some(*h)));
        let up = |g: f64| match fill {
            Some(f) => g.max(f),
            None => g,
        };
        match self.level_of(h, x, z, rk) {
            Some(l) => {
                let b = self.clear(h, base, l);
                let r = pick(b, l, y);
                if r == b {
                    up(r)
                } else {
                    r
                }
            }
            None => up(base),
        }
    }

    /// The deck or tunnel floor at (x, z), if any (the highest).
    pub fn level_at(&self, x: f64, z: f64) -> Option<f64> {
        self.level_at_with(x, z, self.roughness_scale())
    }

    /// `level_at` with the road roughness at scale `rk`.
    pub(crate) fn level_at_with(&self, x: f64, z: f64, rk: f64) -> Option<f64> {
        self.hits(x, z).iter().flatten().filter_map(|h| self.level_of(h, x, z, rk)).reduce(f64::max)
    }

    /// Height of the model's top level (decks over valleys, hills over tunnels): the
    /// ground seen from above, for placing and drawing things on it. Without the ground set
    /// (`level_height_model`): the railway's bed is felt by the wheels (`level_height`) and
    /// drawn from its own triangles, but a thing placed or drawn by plan (a street under a
    /// rail bridge, a road's verge beside the track) stands on the model's ground as before
    /// the bed was felt. The felt top: `level_height(x, z, f64::INFINITY)`.
    #[inline]
    pub fn height_at(&self, x: f64, z: f64) -> f64 {
        self.level_height_model(x, z, f64::INFINITY)
    }

    /// `height_at` without the earth behind walls (`level_height_bare`): what the roads,
    /// junctions and the things standing on them are drawn on, as before the earth was felt
    /// (the earth is drawn over them where it reaches them, and felt there).
    #[inline]
    pub fn height_at_bare(&self, x: f64, z: f64) -> f64 {
        self.level_height_bare(x, z, f64::INFINITY)
    }

    /// The road whose formation contains (x, z) (highest priority first; junction patches
    /// excluded).
    pub fn owner_road(&self, x: f64, z: f64) -> Option<usize> {
        let hits = self.hits(x, z);
        self.owner_of(x, z, &hits).and_then(|k| hits[k].map(|h| h.road))
    }

    /// How high the road that owns (x, z) lies there (`owner_road`), and the junction there, if any.
    /// Rendering only: a road in a tunnel or on a bridge passes under or over them.
    pub fn owner_level(&self, x: f64, z: f64) -> Option<f64> {
        let hits = self.hits(x, z);
        self.owner_of(x, z, &hits).and_then(|k| hits[k].as_ref()).map(|h| self.plane(h, x, z, 0.0))
    }

    pub fn patch_level(&self, x: f64, z: f64) -> Option<f64> {
        let pi = self.patch_at(self.cell(x, z)?, x, z)?;
        Some(self.patch_h_at(pi, x, z, self.patches[pi].p.locate(x, z)))
    }

    /// Height of hit `h`'s asphalt at (x, z) if the point is on it (on a structure: its
    /// level, within the asphalt there; elsewhere the ribbon's plane inside its formation,
    /// not beyond its ends). Rendering only.
    fn asphalt_y(&self, h: &Hit, x: f64, z: f64) -> Option<f64> {
        if self.roads[h.road].street {
            return None;
        }
        if h.gap != NO_GAP {
            let (seg, t, _) = h.raw;
            let lat = self.lateral(h.road, seg, t);
            if lat.flags & flags::CLOSED != 0 || h.d.abs() > lat.asphalt(h.d) {
                return None;
            }
            return self.level_of(h, x, z, self.roughness_scale());
        }
        (h.beyond == 0.0 && h.lat.flags & flags::CLOSED == 0 && h.d.abs() <= h.lat.asphalt(h.d)).then(|| self.plane(h, x, z, self.roughness_scale()))
    }

    /// Fills the caches that are otherwise built at the first query (junction sections,
    /// edge paint, island lookup grids), so that no physics tick or frame pays for them.
    /// The game calls it once after loading a scene; the baker does not need it.
    pub fn warm(&self) {
        for ri in 0..self.roads.len() {
            self.edge_paint(ri);
        }
        for isl in &self.islands {
            if isl.pts.len() >= ISLAND_GRID_FROM {
                isl.grid.get_or_init(|| isl.build_grid());
            }
        }
    }

    /// Whether (x, z) lies on the asphalt of another (non-street, open) ribbon than `ri`
    /// within 0.8 m of the height of `ri`'s own asphalt there (lanes overlapping beside a
    /// node or on a shared deck; a ribbon passing over or under does not count). Rendering
    /// only.
    /// Per sample of ribbon `ri` (section i from sample i to i + 1): whether its
    /// carriageway overlaps another ribbon's asphalt at its height somewhere across its
    /// width (a junction area outside the baked patches: lanes fanning out beside a node
    /// or a deck), widened by 2 samples along the ribbon so the markings do not flicker
    /// on and off. There the ribbon's lane, centre and median markings are not painted, and
    /// its edge lines only where they lie on no other ribbon's asphalt (`paint_hidden`).
    pub fn junction_sections(&self, ri: usize) -> &[bool] {
        self.jsec[ri].get_or_init(|| {
            let ss = &self.roads[ri].samples;
            if self.roads[ri].street {
                return vec![false; ss.len()];
            }
            let raw: Vec<bool> = ss
                .iter()
                .map(|q| {
                    if q.flags & flags::CLOSED != 0 {
                        return false;
                    }
                    let (lo, hi) = (-q.hw[0] + 0.25, q.hw[1] - 0.25);
                    let n = ((hi - lo) / 1.0).ceil().max(1.0) as usize;
                    (0..=n).any(|k| {
                        let d = lo + (hi - lo) * k as f64 / n as f64;
                        let (p, _, _) = self.road_point(ri, q.s, d);
                        self.on_other_asphalt(ri, p[0], p[1])
                    })
                })
                .collect();
            (0..ss.len()).map(|i| raw[i.saturating_sub(2)..(i + 3).min(ss.len())].iter().any(|&b| b)).collect()
        })
    }

    /// Whether a marking of ribbon `ri` at station `s` (an edge line with `edge`, else a
    /// lane, centre or median marking) through (x, z) is left unpainted: in a junction
    /// section, every lane / centre / median marking, and an edge line where it lies on
    /// another ribbon's asphalt. The one predicate for what is drawn and what the tyres
    /// feel as paint.
    pub fn paint_hidden(&self, ri: usize, s: f64, edge: bool, x: f64, z: f64) -> bool {
        let ss = &self.roads[ri].samples;
        let i = ss.partition_point(|q| q.s <= s).saturating_sub(1).min(ss.len().saturating_sub(1));
        if !self.junction_sections(ri).get(i).copied().unwrap_or(false) {
            return false;
        }
        if !edge {
            return true;
        }
        // (the side of the ribbon the point lies on)
        let (seg, t) = self.seg_at(ri, s);
        let (c, n) = (self.point(ri, seg, t, 0.0), self.point(ri, seg, t, 1.0));
        let side = ((x - c[0]) * (n[0] - c[0]) + (z - c[1]) * (n[1] - c[1]) >= 0.0) as usize;
        let ep = self.edge_paint(ri);
        let k = ep.start.partition_point(|&a| a <= s).saturating_sub(1);
        !ep.shown[side].get(k).copied().unwrap_or(true)
    }

    /// Ribbon `ri`'s edge lines in its junction sections, per 0.5 m piece (each section from
    /// sample to sample cut into equal pieces of at most 0.5 m, as drawn) and side: shown
    /// where the piece's middle lies on no other ribbon's asphalt at its height and no other
    /// ribbon owns the surface there (the outer edge of the carriageways' union), then gaps
    /// under `EDGE_GAP` between shown pieces closed and shown runs under `EDGE_STUB` between
    /// hidden ones (or a hidden run and the ribbon's end) dropped: where two ribbons run side
    /// by side their edges cross and part again, and the test alone left isolated stubs of
    /// edge line and short breaks in the outer edge (km 11.6).
    fn edge_paint(&self, ri: usize) -> &EdgePaint {
        const EDGE_GAP: f64 = 2.0;
        const EDGE_STUB: f64 = 3.0;
        self.epaint[ri].get_or_init(|| {
            let ss = &self.roads[ri].samples;
            let jn = self.junction_sections(ri);
            let mut ep = EdgePaint::default();
            let mut inj: Vec<bool> = Vec::new();
            let mut len: Vec<f64> = Vec::new();
            for i in 0..ss.len().saturating_sub(1) {
                let (s0, s1) = (ss[i].s, ss[i + 1].s);
                if !jn[i] {
                    ep.start.push(s0);
                    len.push(s1 - s0);
                    inj.push(false);
                    ep.shown[0].push(true);
                    ep.shown[1].push(true);
                    continue;
                }
                let n = ((s1 - s0) / 0.5).ceil().max(1.0) as usize;
                for k in 0..n {
                    let (sa, sb) = (s0 + (s1 - s0) * k as f64 / n as f64, s0 + (s1 - s0) * (k + 1) as f64 / n as f64);
                    ep.start.push(sa);
                    len.push(sb - sa);
                    inj.push(true);
                    for (side, sg) in [(0usize, -1.0), (1, 1.0)] {
                        let d = sg * (ss[i].hw[side] - shoulder(ss[i].hw[side]));
                        let (p, _, _) = self.road_point(ri, 0.5 * (sa + sb), d);
                        let hidden = self.on_other_asphalt(ri, p[0], p[1]) || self.owner_road(p[0], p[1]).is_some_and(|o| o != ri);
                        ep.shown[side].push(!hidden);
                    }
                }
            }
            let m = ep.start.len();
            for v in ep.shown.iter_mut() {
                // Runs of equal state: (first, past the last).
                let runs = |v: &[bool]| {
                    let mut r = Vec::new();
                    let mut a = 0;
                    for b in 1..=m {
                        if b == m || v[b] != v[a] {
                            r.push((a, b));
                            a = b;
                        }
                    }
                    r
                };
                let rl = |a: usize, b: usize| len[a..b].iter().sum::<f64>();
                for (a, b) in runs(v) {
                    if !v[a] && a > 0 && b < m && rl(a, b) < EDGE_GAP {
                        v[a..b].iter_mut().for_each(|x| *x = true);
                    }
                }
                for (a, b) in runs(v) {
                    let bounded = (a == 0 || !v[a - 1]) && (b == m || !v[b]) && (a > 0 || b < m);
                    if v[a] && bounded && inj[a..b].iter().all(|&j| j) && rl(a, b) < EDGE_STUB {
                        v[a..b].iter_mut().for_each(|x| *x = false);
                    }
                }
            }
            ep
        })
    }

    pub fn on_other_asphalt(&self, ri: usize, x: f64, z: f64) -> bool {
        let hits = self.hits(x, z);
        let Some(y0) = hits.iter().flatten().filter(|h| h.road == ri).find_map(|h| self.asphalt_y(h, x, z)) else { return false };
        hits.iter().flatten().any(|o| o.road != ri && self.asphalt_y(o, x, z).is_some_and(|y| (y - y0).abs() < 0.8))
    }

    /// How many (non-street, open) ribbons have (x, z) on their asphalt within 0.8 m of the
    /// first one's height (2 or more: inside the union of overlapping carriageways).
    /// Rendering only.
    pub fn asphalt_ribbons(&self, x: f64, z: f64) -> usize {
        let hits = self.hits(x, z);
        let mut roads: Vec<usize> = Vec::new();
        let mut y0 = None;
        for o in hits.iter().flatten() {
            let Some(y) = self.asphalt_y(o, x, z) else { continue };
            if (y - *y0.get_or_insert(y)).abs() < 0.8 && !roads.contains(&o.road) {
                roads.push(o.road);
            }
        }
        roads.len()
    }

    /// Junction patch at (x, z) and its signed distance to the paved edge (negative paved),
    /// if the point is inside a patch.
    pub fn patch_sdf(&self, x: f64, z: f64) -> Option<(usize, f64)> {
        let c = self.cell(x, z)?;
        let pi = self.patch_at(c, x, z)?;
        let p = &self.patches[pi].p;
        Some((pi, p.sample(&p.sdf, x, z)))
    }

    /// Distance from (x, z) to the nearest road formation edge, negative inside a
    /// formation (in a junction patch: the paved edge plus a 1 m verge);
    /// `f64::INFINITY` away from every road (rendering: where the terrain mesh must stay
    /// below the road mesh).
    pub fn formation_gap(&self, x: f64, z: f64) -> f64 {
        let mut g = f64::INFINITY;
        for h in self.hits(x, z).iter().flatten() {
            if h.gap != NO_GAP {
                continue;
            }
            let u = h.d.abs() - h.lat.formation(h.d);
            let v = if h.beyond > 0.0 { u.max(0.0).hypot(h.beyond) } else { u };
            g = g.min(v);
        }
        if let Some((pi, sdf)) = self.patch_sdf(x, z) {
            let p = &self.patches[pi].p;
            let w = smoothstep(p.inset(x, z) / p.blend);
            let gp = sdf - 1.0;
            g = if g.is_finite() {
                g + (gp - g) * w
            } else if w > 0.5 {
                gp
            } else {
                g
            };
        }
        g
    }

    /// The kerb height a junction patch adds at (x, z) (0 outside patches and kerbs).
    pub fn patch_kerb(&self, x: f64, z: f64) -> f64 {
        let Some(c) = self.cell(x, z) else { return 0.0 };
        let Some(pi) = self.patch_at(c, x, z) else { return 0.0 };
        let p = &self.patches[pi].p;
        if p.kerb.is_empty() {
            return 0.0;
        }
        let sdf = p.sample(&p.sdf, x, z);
        if sdf <= 0.0 {
            return 0.0;
        }
        p.sample(&p.kerb, x, z) * smoothstep(sdf / KERB_CHAMFER)
    }

    /// Whether road `ri` is a street of a drivable area.
    pub fn is_street(&self, ri: usize) -> bool {
        self.roads[ri].street
    }

    /// Kind of surface of a hit's road (inside its formation).
    fn road_surface(&self, h: &Hit, x: f64, z: f64) -> Surface {
        let lat = &h.lat;
        let ad = h.d.abs();
        let hw = lat.asphalt(h.d);
        if ad > hw {
            return if lat.pavement(h.d) > 0.0 { Surface::Pavement } else { Surface::Verge };
        }
        if lat.flags & flags::CLOSED == 0 {
            let no_edge = if h.d < 0.0 { flags::NO_EDGE_LEFT } else { flags::NO_EDGE_RIGHT };
            if lat.flags & no_edge == 0 {
                let el = hw - shoulder(hw);
                if (ad - el).abs() < 0.5 * LINE_W && !self.paint_hidden(h.road, h.s, true, x, z) {
                    return Surface::Paint;
                }
            }
            if lat.median > 0.05 {
                if ad < lat.median + 0.5 * LINE_W && !self.paint_hidden(h.road, h.s, false, x, z) {
                    return Surface::Paint;
                }
            } else if lat.flags & flags::NO_CENTRE == 0 && ad < 0.5 * LINE_W {
                let dash = (h.s).rem_euclid(DASH_PERIOD) < DASH;
                if (dash || lat.flags & flags::SOLID_CENTRE != 0) && !self.paint_hidden(h.road, h.s, false, x, z) {
                    return Surface::Paint;
                }
            }
        }
        match lat.surf {
            surf::STONE => Surface::Stone,
            surf::GRAVEL => Surface::Ground(Cover::Gravel),
            _ => Surface::Asphalt,
        }
    }

    /// The surface kind under a wheel at (x, z) on the level a point at height `y` belongs
    /// to (`level_height`), and the road hit if it is on a road's formation: where the
    /// ground set stands over the model's level, the surface of the set's part there
    /// (`ground::Part::surface`: ballast on the railway's bed). Where the bed is held level
    /// with a crossing road it is the road's surface.
    pub fn surface_near(&self, x: f64, z: f64, y: f64) -> (Surface, Option<Hit>) {
        if let Some((g, part)) = self.ground.top(self, x, z, y + LEVEL_MARGIN) {
            if g > self.level_height_model(x, z, y) {
                return (part.surface(), None);
            }
        }
        self.surface_near_model(x, z, y)
    }

    /// `surface_near` of the model alone (without the ground set): what a road's mesh and
    /// the things on it are drawn and placed by.
    pub fn surface_near_model(&self, x: f64, z: f64, y: f64) -> (Surface, Option<Hit>) {
        let (sf, h) = self.surface_near_unpainted(x, z, y);
        if sf == Surface::Asphalt && self.zebras.iter().any(|zb| zb.on_bar(x, z)) {
            return (Surface::Paint, h);
        }
        (sf, h)
    }

    /// `surface_near` without the zebra crossings.
    fn surface_near_unpainted(&self, x: f64, z: f64, y: f64) -> (Surface, Option<Hit>) {
        let rk = self.roughness_scale();
        let Some(c) = self.cell(x, z) else { return (Surface::Ground(self.cover.at(x, z)), None) };
        let mut hits = [None; MAX_HITS];
        self.hits_in(c, x, z, &mut hits);
        let patch = self.patch_at(c, x, z);
        // A deck or tunnel floor? (The base level only matters if there is one.)
        let mut best = (f64::NAN, None);
        for h in hits.iter().flatten() {
            if let Some(l) = self.level_of(h, x, z, rk) {
                if best.1.is_none() && best.0.is_nan() {
                    best.0 = self.base_in(patch, x, z, &hits, rk);
                }
                if pick(best.0, l, y) == l {
                    best = (l, Some(*h));
                }
            }
        }
        if let Some(h) = best.1 {
            let raw_of = |h: &Hit| {
                let (seg, t, s) = h.raw;
                Hit { seg, t, s, beyond: 0.0, lat: self.lateral(h.road, seg, t), ..*h }
            };
            let raw = raw_of(&h);
            // (decks side by side at one level, a group's members: the asphalt of any of
            // them is asphalt, whichever deck the level came from)
            if raw.d.abs() > raw.lat.asphalt(raw.d) {
                let others: Vec<Hit> = hits.iter().flatten().filter(|o| o.road != h.road && self.level_of(o, x, z, rk).is_some_and(|l| (l - best.0).abs() < 0.03)).map(raw_of).collect();
                if let Some(o) = others.iter().find(|o| o.d.abs() <= o.lat.asphalt(o.d)) {
                    return (self.road_surface(o, x, z), Some(*o));
                }
                // (between two members' lanes, on both decks: the gore, paved)
                if self.bridge_group(self.roads[h.road].gaps[h.gap as usize].index).is_some() && !others.is_empty() {
                    return (Surface::Asphalt, Some(raw));
                }
            }
            return (if raw.d.abs() <= raw.lat.formation(raw.d) { self.road_surface(&raw, x, z) } else { Surface::Verge }, Some(raw));
        }
        if let Some(pi) = patch {
            let p = &self.patches[pi].p;
            let sdf = p.sample(&p.sdf, x, z);
            // (the islands' tops reach into the patch's border, as their kerbs do)
            if self.on_raised_island(pi, x, z) {
                return (Surface::Island, None);
            }
            if p.inset(x, z) >= 0.5 * p.blend {
                let on = hits.iter().flatten().find(|h| Self::in_formation(h)).copied();
                return if sdf <= 0.0 {
                    if self.on_setts(pi, x, z, &hits) {
                        return (Surface::Stone, on);
                    }
                    (match on.map(|h| h.lat.surf) { Some(surf::STONE) => Surface::Stone, Some(surf::GRAVEL) => Surface::Ground(Cover::Gravel), _ => Surface::Asphalt }, on)
                } else if !p.kerb.is_empty() && p.sample(&p.kerb, x, z) > 0.5 * KERB_UP {
                    (Surface::Pavement, on)
                } else if sdf < 1.0 {
                    (Surface::Verge, on)
                } else {
                    (Surface::Ground(self.cover.at(x, z)), None)
                };
            }
        }
        match hits.iter().flatten().find(|h| Self::in_formation(h)) {
            // (on its verge, on another ribbon's asphalt at the same height - ramps side by
            // side: that asphalt)
            Some(h) if h.d.abs() > h.lat.asphalt(h.d) => {
                let y0 = self.plane(h, x, z, rk);
                match hits.iter().flatten().find(|o| o.road != h.road && Self::in_formation(o) && o.d.abs() <= o.lat.asphalt(o.d) && (self.plane(o, x, z, rk) - y0).abs() < OVERLAP_DY) {
                    Some(o) => (self.road_surface(o, x, z), Some(*o)),
                    None if self.paved_gore(h, x, z, &hits) => (Surface::Asphalt, Some(*h)),
                    None => (self.road_surface(h, x, z), Some(*h)),
                }
            }
            Some(h) => (self.road_surface(h, x, z), Some(*h)),
            None => (Surface::Ground(self.cover.at(x, z)), None),
        }
    }

    /// Whether (x, z) on patch `pi` lies on a square paved in setts (`paint::SETTS`) and off
    /// every street's asphalt (by `SQUARE_EDGE`). A street takes nothing from the square where
    /// it has no asphalt of its own (`Hit::beyond`): past its last point, and under or over
    /// its bridge or tunnel. The junction surface draws a square in setts by this answer; a
    /// pale one (`paint::SQUARE`, `PAVEMENT`) still has the street's asphalt drawn on past the
    /// street's end, and is felt as asphalt all over.
    fn on_setts(&self, pi: usize, x: f64, z: f64, hits: &[Option<Hit>; MAX_HITS]) -> bool {
        let setts = &self.patches[pi].setts;
        !setts.is_empty()
            && setts.iter().any(|(pts, bb)| x >= bb[0] && x <= bb[1] && z >= bb[2] && z <= bb[3] && point_in(pts, x, z))
            && !hits.iter().flatten().any(|h| h.beyond == 0.0 && h.d.abs() <= h.lat.asphalt(h.d) + SQUARE_EDGE)
    }

    /// The setts laid at (x, z) of patch `pi`, wherever the patch is paved: the street's
    /// whose formation holds the point (the first, as the surface is told), else a square's
    /// (`on_setts`). The street if any, and the point's place on the paving.
    fn patch_lay(&self, pi: usize, x: f64, z: f64, hits: &[Option<Hit>; MAX_HITS]) -> Option<(Option<usize>, [f64; 2])> {
        if let Some(h) = hits.iter().flatten().find(|h| Self::in_formation(h)) {
            if h.lat.surf == surf::STONE {
                return Some((Some(h.road), Self::place_of(h)));
            }
        }
        self.on_setts(pi, x, z, hits).then_some((None, [x, -z]))
    }

    /// What patch `pi`'s raster cell (ix, iz) holds (`PatchRt::lay`), worked out the first
    /// time it is asked for from the 16 nodes round it.
    fn lay_cell(&self, pi: usize, ix: usize, iz: usize) -> u16 {
        let pr = &self.patches[pi];
        let p = &pr.p;
        let slot = &pr.lay[iz * (p.nx - 1) + ix];
        let known = slot.load(Ordering::Relaxed);
        if known != LAY_UNKNOWN {
            return known;
        }
        let kind = |lay: Option<(Option<usize>, [f64; 2])>| match lay {
            None => LAY_NONE,
            Some((None, _)) => LAY_SQUARE,
            Some((Some(r), _)) => u16::try_from(r).ok().filter(|&r| r < (u16::MAX >> 4) - LAY_ROAD).map_or(LAY_MIXED, |r| r + LAY_ROAD),
        };
        let lay_at = |qx: f64, qz: f64| kind(self.patch_lay(pi, qx, qz, &self.hits(qx, qz)));
        // The nodes from one before the cell to one past it: 1 stone, 2 other paving, 0 off
        // the paving (clamped at the patch's rectangle).
        let mut node = [[0u16; 4]; 4];
        let mut what = [[LAY_NONE; 4]; 4];
        for (j, row) in node.iter_mut().enumerate() {
            for (i, v) in row.iter_mut().enumerate() {
                let (nx, nz) = ((ix + i).saturating_sub(1).min(p.nx - 1), (iz + j).saturating_sub(1).min(p.nz - 1));
                what[j][i] = lay_at(p.x0 + nx as f64 * p.cell, p.z0 + nz as f64 * p.cell);
                *v = if what[j][i] != LAY_NONE {
                    1
                } else if p.sdf[nz * p.nx + nx] < 0.0 {
                    2
                } else {
                    0
                };
            }
        }
        let mut code = lay_at(p.x0 + (ix as f64 + 0.5) * p.cell, p.z0 + (iz as f64 + 0.5) * p.cell);
        let mut full = 0u16;
        for (k, (i, j)) in [(1usize, 1usize), (2, 1), (1, 2), (2, 2)].into_iter().enumerate() {
            if what[j][i] != code {
                code = LAY_MIXED;
            }
            if node[j][i] == 1 && (j - 1..=j + 1).all(|b| (i - 1..=i + 1).all(|a| node[b][a] != 2)) {
                full |= 1 << k;
            }
        }
        let code = code << 4 | full;
        slot.store(code, Ordering::Relaxed);
        code
    }

    /// The setts a tyre meets at (x, z) of patch `pi`: how much of them (1 in full; less
    /// within a raster cell of other paving, eased, so the tyres meet no lip where setts
    /// and asphalt meet in a junction) and the height felt of them at the point's place
    /// (`setts::felt`). With no hits in hand
    /// (the patch's core, a tyre's contact rays) the cell's street is located alone where
    /// the cell's corners and middle all lie on that street's setts; any other cell, and a
    /// point its cell's street does not hold, is `patch_lay`. (That differs from `patch_lay`
    /// only where another street's formation, earlier in the index, cuts a cell without
    /// reaching its corners or its middle: less than half a cell.)
    fn patch_felt(&self, pi: usize, x: f64, z: f64, (ix, iz, fx, fz): (usize, usize, f64, f64), hits: Option<&[Option<Hit>; MAX_HITS]>) -> Option<(f64, f64)> {
        let code = self.lay_cell(pi, ix, iz);
        let full = code & 15;
        if full == 0 {
            return None;
        }
        let w = if full == 15 {
            1.0
        } else {
            let c = |k: u16| (full >> k & 1) as f64;
            (c(0) * (1.0 - fx) + c(1) * fx) * (1.0 - fz) + (c(2) * (1.0 - fx) + c(3) * fx) * fz
        };
        let lay = match (hits, code >> 4) {
            (Some(hits), _) => self.patch_lay(pi, x, z, hits),
            (None, LAY_NONE) => None,
            (None, LAY_SQUARE) => Some((None, [x, -z])),
            (None, LAY_MIXED) => self.patch_lay(pi, x, z, &self.hits(x, z)),
            (None, road) => {
                let road = (road - LAY_ROAD) as usize;
                if w > 0.0 {
                    if let Some(f) = self.cell_felt(pi, ix, iz, fx, fz, road) {
                        return Some((w, f));
                    }
                }
                match self.cell(x, z).and_then(|c| self.locate_in(c, road, x, z)) {
                    Some(h) if Self::in_formation(&h) && h.lat.surf == surf::STONE => Some((Some(road), Self::place_of(&h))),
                    _ => self.patch_lay(pi, x, z, &self.hits(x, z)),
                }
            }
        };
        lay.filter(|_| w > 0.0).map(|(_, at)| (w, crate::setts::felt(at[0], at[1])))
    }

    /// The setts of street `road` felt at (fx, fz) of cell (ix, iz) of patch `pi`'s raster,
    /// from the cell's own places (`PlaceCell`) where the cell lies in one of the street's
    /// sections and the surface through them is the street's own place within `PLACE_TOL`
    /// (`PLACE_FITTED`), from the section alone where a section's line crosses the cell
    /// (`PLACE_WALKED`); None where the street is to be located at each point. The places are worked out the first time the cell is asked for, the
    /// same values whoever writes them.
    #[inline]
    fn cell_felt(&self, pi: usize, ix: usize, iz: usize, fx: f64, fz: f64, road: usize) -> Option<f64> {
        let pr = &self.patches[pi];
        let n = pr.p.nx - 1;
        let cells = pr.place.get_or_init(|| (0..n * (pr.p.nz - 1)).map(|_| PlaceCell { state: AtomicU8::new(PLACE_UNKNOWN), at: Default::default() }).collect());
        let c = &cells[iz * n + ix];
        let mut state = c.state.load(Ordering::Acquire);
        if state == PLACE_UNKNOWN {
            state = self.cell_place_make(pi, ix, iz, road, c);
        }
        match state {
            PLACE_FITTED => {
                let (a, b) = (fit3(fx), fit3(fz));
                let l = |k: usize| {
                    let v = |i: usize| f32::from_bits(c.at[k + i].load(Ordering::Relaxed)) as f64;
                    let row = |r: usize| v(r) * a[0] + v(r + 1) * a[1] + v(r + 2) * a[2];
                    row(0) * b[0] + row(3) * b[1] + row(6) * b[2]
                };
                Some(crate::setts::felt_samples(l(0), l(9)))
            }
            PLACE_WALKED => {
                let p = &pr.p;
                let at = self.walk_place(road, c.at[0].load(Ordering::Relaxed) as usize, [p.x0 + (ix as f64 + fx) * p.cell, p.z0 + (iz as f64 + fz) * p.cell])?;
                Some(crate::setts::felt(at[0], at[1]))
            }
            _ => None,
        }
    }

    /// Works out cell (ix, iz)'s places (`cell_felt`) and its state.
    #[cold]
    fn cell_place_make(&self, pi: usize, ix: usize, iz: usize, road: usize, c: &PlaceCell) -> u8 {
        let p = &self.patches[pi].p;
        // The street's own place at a point of the cell (u, v in cells from its corner),
        // where the point lies well inside its setts.
        let own = |u: f64, v: f64| {
            let (x, z) = (p.x0 + (ix as f64 + u) * p.cell, p.z0 + (iz as f64 + v) * p.cell);
            let h = self.cell(x, z).and_then(|ci| self.locate_in(ci, road, x, z))?;
            (h.beyond == 0.0 && h.lat.surf == surf::STONE && h.lat.formation(h.d) - h.d.abs() >= PLACE_INSIDE).then(|| (Self::place_of(&h), h.seg))
        };
        let points = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75), (0.25, 0.5), (0.75, 0.5), (0.5, 0.25), (0.5, 0.75)];
        let state = (|| {
            let mut k = [[0.0f64; 2]; 9];
            let mut segs = [0usize; 17];
            for (i, at) in k.iter_mut().enumerate() {
                (*at, segs[i]) = own((i % 3) as f64 * 0.5, (i / 3) as f64 * 0.5)?;
            }
            // (a cell a section's line crosses has a kink in its place, which the checked
            // points may miss near a corner: only a cell in one section is fitted)
            let mut within = true;
            let mut between = [[0.0f64; 2]; 8];
            for (n, (at, (u, v))) in between.iter_mut().zip(points).enumerate() {
                (*at, segs[9 + n]) = own(u, v)?;
                let (a, b) = (fit3(u), fit3(v));
                for j in 0..2 {
                    let row = |r: usize| k[r][j] * a[0] + k[r + 1][j] * a[1] + k[r + 2][j] * a[2];
                    within &= (row(0) * b[0] + row(3) * b[1] + row(6) * b[2] - at[j]).abs() <= PLACE_TOL;
                }
            }
            if within && segs.iter().all(|&g| g == segs[0]) {
                // In the tile's samples, less the whole tiles under the first corner (`f32`
                // keeps 0.5 um there).
                for (i, a) in c.at.iter().enumerate() {
                    let j = i / 9;
                    let whole = (k[0][j] / crate::setts::TILE[j]).floor() * crate::setts::TILE[j];
                    a.store((((k[i % 9][j] - whole) * crate::setts::FELT_PER_M) as f32).to_bits(), Ordering::Relaxed);
                }
                return Some(PLACE_FITTED);
            }
            // The section under the cell's middle, where the walk from it gives the very
            // place the street's location does at all 17 points.
            let xz = |u: f64, v: f64| [p.x0 + (ix as f64 + u) * p.cell, p.z0 + (iz as f64 + v) * p.cell];
            let seg = segs[4];
            let nine = (0..9).map(|i| ((i % 3) as f64 * 0.5, (i / 3) as f64 * 0.5));
            let same = nine.chain(points).zip(k.iter().chain(&between)).all(|((u, v), at)| self.walk_place(road, seg, xz(u, v)) == Some(*at));
            same.then(|| {
                c.at[0].store(seg as u32, Ordering::Relaxed);
                PLACE_WALKED
            })
        })()
        .unwrap_or(PLACE_EXACT);
        c.state.store(state, Ordering::Release);
        state
    }

    /// The place of `p` on street `ri`'s setts (`place_of` of its hit) by the walk from
    /// section `i` alone, without the cross-section: for a point known to lie inside the
    /// street's formation, off its ends (`cell_place_make`). None where the walk does not
    /// settle in a section, and on a street with a bridge or a tunnel.
    #[inline]
    fn walk_place(&self, ri: usize, mut i: usize, p: [f64; 2]) -> Option<[f64; 2]> {
        let r = &self.roads[ri];
        if !r.gaps.is_empty() {
            return None;
        }
        let last = r.segs.len() - 1;
        let mut dir = 0i32;
        for _ in 0..8 {
            let sg = &r.segs[i];
            let t = sg.invert_t(p);
            if t < 0.0 && i > 0 && dir <= 0 {
                i -= 1;
                dir = -1;
            } else if t > 1.0 && i < last && dir >= 0 {
                i += 1;
                dir = 1;
            } else {
                return (0.0..=1.0).contains(&t).then(|| [sg.d_at(p, t), sg.s0 + t * sg.len]);
            }
        }
        None
    }

    /// The raster cells of junction patches read on a street's setts so far: how many take
    /// the place from the cell's own places or its section (`PLACE_FITTED`, `PLACE_WALKED`),
    /// and how many locate the street at each point (`cell_felt`).
    pub fn sett_cells(&self) -> [usize; 2] {
        let mut n = [0; 2];
        for c in self.patches.iter().filter_map(|pr| pr.place.get()).flat_map(|c| c.iter()) {
            match c.state.load(Ordering::Acquire) {
                PLACE_FITTED | PLACE_WALKED => n[0] += 1,
                PLACE_EXACT => n[1] += 1,
                _ => {}
            }
        }
        n
    }

    /// How much of a stone street's roughness the tyres meet at (x, z), 0 to 1: 1 on setts,
    /// less where they are eased into other paving (`Lateral::stone`, `patch_felt`).
    pub fn sett_share(&self, x: f64, z: f64) -> f64 {
        let hits = self.hits(x, z);
        if let Some(pi) = self.cell(x, z).and_then(|c| self.patch_at(c, x, z)) {
            let pr = &self.patches[pi];
            if pr.p.inset(x, z) >= pr.p.blend {
                return if pr.stone { self.patch_felt(pi, x, z, pr.p.locate(x, z), Some(&hits)).map_or(0.0, |l| l.0) } else { 0.0 };
            }
        }
        hits.iter().flatten().find(|h| Self::in_formation(h)).map_or(0.0, |h| h.lat.stone)
    }

    /// A hit's place on its street's setts: across from the centre line, along by the
    /// whole road's stations (the same in a scene pack and in every scene brick); past the
    /// street's end straight on from its last section. On a bridge or in a tunnel a hit is told
    /// from the structure's nearer end (`walk`): there the station is the one it was found at.
    #[inline]
    fn place_of(h: &Hit) -> [f64; 2] {
        [h.d, if h.gap != NO_GAP { h.raw.2 } else if h.seg == 0 && h.t <= 0.0 { h.s - h.beyond } else { h.s + h.beyond }]
    }

    /// The setts laid under a point on the level a point at height `y` belongs to: the
    /// street they belong to (None on a square paved in setts) and the point's place on the
    /// paving, (across, along) [m], which `setts` reads. None where the surface is not
    /// stone. On a street, and on a junction that is the street's, across is the offset
    /// from its centre line and along its station; on a square the fans run north: east and
    /// north in the scene's metres, which a scene pack and its bricks share.
    pub fn sett_lay(&self, x: f64, z: f64, y: f64) -> Option<(Option<usize>, [f64; 2])> {
        let (sf, hit) = self.surface_near_model(x, z, y);
        if sf != Surface::Stone {
            return None;
        }
        match hit {
            Some(h) if h.lat.surf == surf::STONE => Some((Some(h.road), Self::place_of(&h))),
            _ => Some((None, [x, -z])),
        }
    }

    /// A point's place on the setts laid there (`sett_lay`), None off the stone.
    pub fn sett_place(&self, x: f64, z: f64, y: f64) -> Option<[f64; 2]> {
        self.sett_lay(x, z, y).map(|l| l.1)
    }

    /// The place of (x, z) on street `road`'s setts, for a point known to belong to it near
    /// station `near` (a corner of a piece of its paving): the terrain's own answer where
    /// that lies within `SETT_NEAR` of the station, else the section at the station carried
    /// straight on (past the street's end, off its reach, or where the street passes by
    /// again and the nearer pass is the other one).
    pub fn sett_place_on(&self, road: usize, x: f64, z: f64, near: f64) -> [f64; 2] {
        if let Some(h) = self.locate(road, x, z) {
            let at = Self::place_of(&h);
            if (at[1] - near).abs() <= SETT_NEAR {
                return at;
            }
        }
        let ss = &self.roads[road].samples;
        let (seg, t) = self.seg_at(road, near.clamp(ss[0].s, ss[ss.len() - 1].s));
        let sg = &self.roads[road].segs[seg];
        let c = [sg.c0[0] + t * sg.dc[0], sg.c0[1] + t * sg.dc[1]];
        let n = [sg.n0[0] + t * sg.dn[0], sg.n0[1] + t * sg.dn[1]];
        let l = n[0].hypot(n[1]);
        let n = [n[0] / l, n[1] / l];
        let q = [x - c[0], z - c[1]];
        [q[0] * n[0] + q[1] * n[1], sg.s0 + t * sg.len + q[0] * n[1] - q[1] * n[0]]
    }

    /// The surface kind at (x, z) on the model's top level, seen from above (as `height_at`:
    /// without the ground set; a street under a rail bridge is its asphalt).
    pub fn surface(&self, x: f64, z: f64) -> (Surface, Option<Hit>) {
        self.surface_near_model(x, z, f64::INFINITY)
    }

    /// Point on a road at distance `s` (clamped) and lateral offset `d`, with the road's
    /// heading there (radians, game convention: 0 = +X, positive towards -Z) and the height
    /// of that road's own level there (the deck on a bridge, the floor in a tunnel).
    pub fn road_point(&self, road: usize, s: f64, d: f64) -> ([f64; 2], f64, f64) {
        let r = &self.roads[road];
        let (seg, t) = self.seg_at(road, s);
        let p = self.point(road, seg, t, d);
        let sg = &r.segs[seg];
        // Heading from the interpolated normal: continuous along the road.
        let n = [sg.n0[0] + t * sg.dn[0], sg.n0[1] + t * sg.dn[1]];
        let tng = [n[1], -n[0]];
        let yaw = (-tng[1]).atan2(tng[0]);
        let own = self.centre_y(road, seg, t) + self.lateral(road, seg, t).offset(d);
        (p, yaw, self.level_height(p[0], p[1], own + 0.3))
    }

    /// The road's own cross-section height at (s, d), without roughness, junction blending
    /// or embankments (the design surface).
    pub fn design_y(&self, road: usize, s: f64, d: f64) -> f64 {
        let (seg, t) = self.seg_at(road, s);
        self.centre_y(road, seg, t) + self.lateral(road, seg, t).offset(d)
    }

    /// Nearest open (not closed-off) section of road `ri` to (x, z): (s, lateral offset d,
    /// road heading yaw).
    pub fn nearest_on(&self, ri: usize, x: f64, z: f64) -> Option<(f64, f64, f64)> {
        let r = self.roads.get(ri)?;
        let (_, i) = self.near.roads[ri].nearest(x, z, f64::INFINITY)?;
        Some(Self::section_at(&r.samples[i], x, z))
    }

    /// A section as seen from (x, z): (its station, the lateral offset, the road's heading).
    pub(crate) fn section_at(s: &RoadSample, x: f64, z: f64) -> (f64, f64, f64) {
        let d = (x - s.p[0]) * s.n[0] + (z - s.p[1]) * s.n[1];
        let tng = [s.n[1], -s.n[0]];
        (s.s, d, (-tng[1]).atan2(tng[0]))
    }

    /// Linear-scan reference of [`nearest_on`] (tests).
    pub fn nearest_on_brute(&self, ri: usize, x: f64, z: f64) -> Option<(f64, f64, f64)> {
        let r = self.roads.get(ri)?;
        let mut best: Option<(f64, usize)> = None;
        for (i, s) in r.samples.iter().enumerate() {
            if s.flags & flags::CLOSED != 0 {
                continue;
            }
            let d2 = (s.p[0] - x).powi(2) + (s.p[1] - z).powi(2);
            if best.is_none_or(|b| d2 < b.0) {
                best = Some((d2, i));
            }
        }
        let (_, i) = best?;
        Some(Self::section_at(&r.samples[i], x, z))
    }

    /// Nearest road section to (x, z) ([`nearest`]): (road, s, lateral offset d, road
    /// heading yaw).
    pub fn nearest_section(&self, x: f64, z: f64) -> Option<(usize, f64, f64, f64)> {
        let owner = self.owner_road(x, z).map(|ri| (0, ri));
        let (_, ri, i) = nearest(&[self], owner, x, z, f64::INFINITY, &|_, _| true)?;
        let (s, d, yaw) = Self::section_at(&self.roads[ri].samples[i], x, z);
        Some((ri, s, d, yaw))
    }
}

/// The road at (x, z) over one or more parts of a scene's ground, of the roads `takes`
/// lets through (by part and road): (part, road, section). The road whose formation holds
/// the point (`owner`) wins; else, of the roads passing within 60 m of the nearest open
/// road point (itself within `reach`), the one with the smallest lateral offset at its
/// nearest point. A road in several parts counts once, by its own number.
pub(crate) fn nearest(parts: &[&SceneTerrain], owner: Option<(usize, usize)>, x: f64, z: f64, reach: f64, takes: &dyn Fn(usize, usize) -> bool) -> Option<(usize, usize, usize)> {
    if let Some((k, ri)) = owner.filter(|&(k, ri)| takes(k, ri)) {
        if let Some((_, i)) = parts[k].near.roads[ri].nearest(x, z, f64::INFINITY) {
            return Some((k, ri, i));
        }
    }
    let trees = || parts.iter().enumerate().flat_map(|(k, t)| t.near.roads.iter().enumerate().map(move |(ri, tr)| (k, ri, tr))).filter(|&(k, ri, _)| takes(k, ri));
    let mut d02 = reach * reach;
    let mut any = false;
    for (_, _, tr) in trees() {
        if let Some((d2, _)) = tr.nearest(x, z, d02) {
            d02 = d2;
            any = true;
        }
    }
    if !any {
        return None;
    }
    let d0 = d02.sqrt();
    // (Squared and rounded, the bound may sit below a d² whose root is d0 + 60: widen it a
    // little and filter on the root.)
    let bound = (d0 + 60.0) * (d0 + 60.0) * (1.0 + 1e-9) + 1e-9;
    let mut per: Vec<(u32, f64, f64, (usize, usize, usize))> = trees()
        .filter_map(|(k, ri, tr)| {
            let (d2, i) = tr.nearest(x, z, bound).filter(|b| b.0.sqrt() <= d0 + 60.0)?;
            let (_, d, _) = SceneTerrain::section_at(&parts[k].roads[ri].samples[i], x, z);
            Some((parts[k].pieces[ri].id, d2, d.abs(), (k, ri, i)))
        })
        .collect();
    per.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    per.dedup_by_key(|p| p.0);
    per.into_iter().min_by(|a, b| a.2.total_cmp(&b.2)).map(|p| p.3)
}

/// Of two levels, the one a point at height `y` stands on: the highest not more than
/// `LEVEL_MARGIN` above it, else the lowest.
#[inline]
fn pick(a: f64, b: f64, y: f64) -> f64 {
    let lim = y + LEVEL_MARGIN;
    match (a <= lim, b <= lim) {
        (true, true) => a.max(b),
        (true, false) => a,
        (false, true) => b,
        (false, false) => a.min(b),
    }
}

/// Whether (x, z) lies inside the closed polygon `pts` (even-odd).
fn point_in(pts: &[[f64; 2]], x: f64, z: f64) -> bool {
    let n = pts.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        if (a[1] > z) != (b[1] > z) && x < a[0] + (z - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            inside = !inside;
        }
    }
    inside
}

/// A raised island's outline with its lookup grid, for the game's drawing (the same inward
/// distance as the physics' kerbs, `SceneTerrain::patch_height`, to the bit).
pub struct IslandOutline(IslandRt);

impl IslandOutline {
    pub fn new(i: &Island) -> IslandOutline {
        IslandOutline(island_rt(i))
    }

    /// The island's kerb height [m].
    pub fn kerb(&self) -> f64 {
        self.0.kerb
    }

    /// The outline's points.
    pub fn pts(&self) -> &[[f64; 2]] {
        &self.0.pts
    }

    /// The outline's bounding box (x min, x max, z min, z max).
    pub fn bb(&self) -> [f64; 4] {
        self.0.bb
    }

    /// Inward distance of (x, z) from the outline (negative outside), None farther than
    /// `margin` outside its bounding box. Inside the box from the grid, in the margin
    /// round it by walking every edge (the grid covers the box only); the same bits.
    pub fn inset(&self, x: f64, z: f64, margin: f64) -> Option<f64> {
        let b = &self.0.bb;
        if x < b[0] - margin || x > b[1] + margin || z < b[2] - margin || z > b[3] + margin {
            return None;
        }
        if x < b[0] || x > b[1] || z < b[2] || z > b[3] {
            let isl = &self.0;
            let best = (0..isl.pts.len()).map(|i| isl.edge_dist(i, x, z)).fold(f64::INFINITY, f64::min);
            // (outside the box no crossing count can be odd)
            return Some(-best);
        }
        self.0.inset(x, z)
    }
}

fn island_rt(i: &Island) -> IslandRt {
    let mut bb = [f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY];
    for p in &i.pts {
        bb = [bb[0].min(p[0]), bb[1].max(p[0]), bb[2].min(p[1]), bb[3].max(p[1])];
    }
    IslandRt { pts: i.pts.clone(), bb, kerb: i.kerb, grid: std::sync::OnceLock::new() }
}

/// Per section and side, how far from the centre line the embankment may reach: 0.85 of
/// the radius on the inside of curves (the smallest within 30 m either side), unlimited
/// outside.
fn inner_limits(ss: &[RoadSample], ds0: f64) -> Vec<[f64; 2]> {
    let n = ss.len();
    let kappa: Vec<f64> = (0..n)
        .map(|i| {
            let (a, b) = (&ss[i.saturating_sub(1)], &ss[(i + 1).min(n - 1)]);
            let ds = (b.s - a.s).max(1e-9);
            // Turning right (towards +n) rotates the normal clockwise in (x, z).
            let cross = a.n[0] * b.n[1] - a.n[1] * b.n[0];
            cross.asin() / ds
        })
        .collect();
    let lim_at = |i: usize, side: f64| {
        let k = side * kappa[i];
        if k > 1e-6 {
            0.85 / k
        } else {
            1e9
        }
    };
    let w = (30.0 / ds0.max(1e-9)).ceil() as usize;
    (0..n)
        .map(|i| {
            let r = i.saturating_sub(w)..(i + w + 1).min(n);
            let mut out = [1e9f64; 2];
            for j in r {
                out[0] = out[0].min(lim_at(j, -1.0));
                out[1] = out[1].min(lim_at(j, 1.0));
            }
            out
        })
        .collect()
}

// (`height` and `mu_scale`, the top seen from above, are the model's: no physics asks them;
// the wheels ask `height_near` and `ground_near`, which feel the ground set)
impl Terrain for SceneTerrain {
    #[inline]
    fn height(&self, x: f64, z: f64) -> f64 {
        self.height_at(x, z)
    }

    fn mu_scale(&self, x: f64, z: f64) -> f64 {
        self.surface(x, z).0.mu()
    }

    #[inline]
    fn height_near(&self, x: f64, z: f64, y: f64) -> f64 {
        self.level_height(x, z, y)
    }

    fn mu_near(&self, x: f64, z: f64, y: f64) -> f64 {
        self.surface_near(x, z, y).0.mu()
    }

    fn ground_near(&self, x: f64, z: f64, y: f64) -> Ground {
        self.surface_near(x, z, y).0.ground(self.moisture())
    }

    // `flat_region` stays `None`: nothing on a real road is exactly flat (gradient,
    // crossfall), so the tyre always uses the enveloping contact.
}

#[cfg(test)]
mod place_cell_tests {
    use super::*;

    /// Every raster cell of the scene's junctions that takes a street's place from its
    /// own nine places (`PLACE_FITTED`) gives the height of the setts the located street
    /// does, within the stated 0.06 mm, on a grid of 9 by 9 over the cell with its
    /// corners and edges; so does a cell read from its section (`PLACE_WALKED`, the very
    /// place at the 17 points it was made from). Also what the cells' places take: the largest patch's memory and the time of
    /// the first reading there, which allocates them (inside a physics step).
    #[test]
    fn cells_hold_the_streets_place() {
        let dir = std::env::var_os("M7_SCENES")
            .filter(|v| !v.is_empty())
            .map_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenes"), std::path::PathBuf::from);
        let path = dir.join("tusa-cefalu.m7scene");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("*** SKIPPED: {} not found, nothing checked ***", path.display());
            return;
        };
        let t = SceneTerrain::new(&crate::format::Scene::from_bytes(&bytes).expect("read scene"));
        let (mut n, mut worst, mut worst_place) = ([0usize; 3], 0.0f64, 0.0f64);
        let (mut worst_walked, mut unsettled) = (0.0f64, 0usize);
        let (mut largest, mut first) = (0usize, std::time::Duration::ZERO);
        for (pi, pr) in t.patches.iter().enumerate() {
            if !pr.stone {
                continue;
            }
            let p = &pr.p;
            for iz in 0..p.nz - 1 {
                for ix in 0..p.nx - 1 {
                    let code = t.lay_cell(pi, ix, iz);
                    if code & 15 != 15 || code >> 4 < LAY_ROAD {
                        continue;
                    }
                    let road = ((code >> 4) - LAY_ROAD) as usize;
                    let cells = (p.nx - 1) * (p.nz - 1);
                    let started = std::time::Instant::now();
                    let made = pr.place.get().is_none();
                    t.cell_felt(pi, ix, iz, 0.5, 0.5, road);
                    if made && cells > largest {
                        (largest, first) = (cells, started.elapsed());
                    }
                    let state = pr.place.get().unwrap()[iz * (p.nx - 1) + ix].state.load(Ordering::Acquire);
                    n[(state - PLACE_EXACT) as usize] += 1;
                    if state == PLACE_EXACT {
                        continue;
                    }
                    for k in 0..81 {
                        let (fx, fz) = ((k % 9) as f64 / 8.0, (k / 9) as f64 / 8.0);
                        let (x, z) = (p.x0 + (ix as f64 + fx) * p.cell, p.z0 + (iz as f64 + fz) * p.cell);
                        let h = t.cell(x, z).and_then(|c| t.locate_in(c, road, x, z)).expect("the street under its cell");
                        let at = SceneTerrain::place_of(&h);
                        let own = crate::setts::felt(at[0], at[1]);
                        // (a walk that does not settle hands the point to the location)
                        let Some(felt) = t.cell_felt(pi, ix, iz, fx, fz, road) else {
                            assert!(state == PLACE_WALKED);
                            unsettled += 1;
                            continue;
                        };
                        assert!((felt - own).abs() <= 6e-5, "cell ({ix}, {iz}) of patch {pi}, state {state}, at ({fx}, {fz}): {:.4} mm off", (felt - own).abs() * 1e3);
                        if state == PLACE_WALKED {
                            worst_walked = worst_walked.max((felt - own).abs());
                            continue;
                        }
                        worst = worst.max((felt - own).abs());
                        // (the place itself, from the fitted surface as `cell_felt` reads it)
                        let c = &pr.place.get().unwrap()[iz * (p.nx - 1) + ix];
                        let (a, b) = (fit3(fx), fit3(fz));
                        for j in 0..2 {
                            let v = |i: usize| f32::from_bits(c.at[j * 9 + i].load(Ordering::Relaxed)) as f64;
                            let row = |r: usize| v(r) * a[0] + v(r + 1) * a[1] + v(r + 2) * a[2];
                            let fit = (row(0) * b[0] + row(3) * b[1] + row(6) * b[2]) / crate::setts::FELT_PER_M;
                            let tile = crate::setts::TILE[j];
                            let off = (fit - at[j]).rem_euclid(tile);
                            worst_place = worst_place.max(off.min(tile - off));
                        }
                    }
                }
            }
        }
        println!(
            "{} fitted, {} walked, {} located cells; fitted cells within {:.4} mm of height and {:.3} mm of place, walked within {:.4} mm ({} points handed on); the largest patch's places: {} cells, {} kB, first reading {:.2} ms",
            n[1],
            n[2],
            n[0],
            worst * 1e3,
            worst_place * 1e3,
            worst_walked * 1e3,
            unsettled,
            largest,
            largest * std::mem::size_of::<PlaceCell>() / 1000,
            first.as_secs_f64() * 1e3
        );
        assert!(n[1] + n[2] > 20 * n[0] && n[1] + n[2] > 500, "{n:?}");
    }
}
