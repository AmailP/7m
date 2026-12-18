//! The Test Yard: a driving-school course on asphalt outside the parking lot's south
//! wall, through a gate in its east end (plain data, no Bevy). One continuous run of ten
//! challenges on one driving line, marked with paint and cones: a start box, a slalom
//! through four cones, one lap of a wet pad inside a ring of cones, a drift exit through
//! an angled gate, three offset cone gates, a stop box, a full turn round a single cone,
//! a figure of eight round two cones, a hill start on a 12 % ramp and a reverse into a
//! gap between two parked cars, the finish.
//!
//! The ground is the training area's machinery (`training::Area`): the yard is asphalt
//! (rigid, the tyre's reference dry surface, friction scale 1), the wet pad and the ramp
//! are pieces. Coordinates: world X east, Z south, as the lot.
//!
//! The wet pad's friction (`WET_MU`) comes from published wet-asphalt figures: a period
//! vehicle-dynamics textbook's table of average road adhesion coefficients (asphalt and
//! concrete dry, peak 0.8-0.9; asphalt wet, peak 0.5-0.7; the figures as recalled from
//! that table, not re-read for this work: flagged). The tyre model's friction is that of
//! dry asphalt, so the pad scales it by wet over dry: 0.6 / 0.85 at the middles of the
//! two ranges, the band 0.5 / 0.9 to 0.7 / 0.8 (`WET_BAND`). The model scales peak and
//! sliding friction alike and keeps the slip stiffness (`docs/design.md`, surfaces): a
//! limit, flagged there.

use crate::training::{Area, Kind, Look, Piece};
use m7_physics::Ground;
use std::f64::consts::TAU;

/// z of the lot's south wall, inner face.
pub const WALL_Z: f64 = 60.0;
/// The gate in the south wall (x range) [m]: its east end, where the lot's loop lane
/// runs past the bay rows' ends (x 91-100).
pub const GATE_X: [f64; 2] = [91.5, 99.0];
/// The place: x0, x1, z0, z1 (z0 the wall's outer face). Asphalt east to the line of
/// the lot's east wall's outer face (x 100.6), where the Scrub Loop's ground begins: the
/// two meet on that line and share no ground (a run under way survives a wide line over
/// it: `course_run::follow`).
pub const BOUNDS: [f64; 4] = [-60.0, 100.6, WALL_Z + 0.6, 245.0];

/// The Test Yard in the table of timed places (`challenges`): one run from the start box
/// through the challenges, to the parking gap.
pub const PLACE: crate::challenges::PlaceDef = crate::challenges::PlaceDef {
    key: "yard",
    label: "TEST YARD",
    record_word: "YARD",
    missed: ["CHALLENGE", "CHALLENGES"],
    armed: "go when ready",
    lot: Some(crate::challenges::Challenge {
        area: || &TestYard::shared().area,
        course: |at| crate::courses::Course::yard(TestYard::shared(), at),
        cones: || &TestYard::shared().cones,
        starts: || {
            let y = TestYard::shared();
            let named = y.start_names().into_iter();
            named
                .filter_map(|n| y.start(&n).map(|(p, yaw)| (n, p, yaw)))
                .collect()
        },
        // (Between the box and the yard's east edge, facing the gate.)
        board: |b| (b[1] + 1.2, 0.0),
    }),
};
/// Wet over dry asphalt (see the module notes): the figure used and its source band.
pub const WET_MU: f64 = 0.6 / 0.85;
#[cfg_attr(not(test), allow(dead_code))]
pub const WET_BAND: [f64; 2] = [0.5 / 0.9, 0.7 / 0.8];
/// The hill start's ramp grade (the brief's figure).
pub const RAMP_GRADE: f64 = 0.12;
const FACE: f64 = 0.02;

/// What a challenge asks.
#[derive(Clone, Debug)]
pub enum Check {
    /// Cross the line a → b (either way).
    Gate { a: [f64; 2], b: [f64; 2] },
    /// Go once round `c` within `r` (an angle of 2π about it).
    Round { c: [f64; 2], r: f64 },
    /// Round `c[0]` one way and `c[1]` the other, each once, within `r`.
    Eight { c: [[f64; 2]; 2], r: f64 },
    /// Stop (below 0.2 m/s) with the nose inside the box (corners in order, the far side
    /// a → b first: past it is over the line).
    StopBox {
        far: [[f64; 2]; 2],
        near: [[f64; 2]; 2],
    },
    /// Stop with the nose within `depth` behind the line a → b (crossing it before
    /// stopping is over the line), then go on.
    StopLine {
        a: [f64; 2],
        b: [f64; 2],
        depth: f64,
    },
    /// Come to rest inside the box (its centre inside, at most 20° off its axis), backed
    /// in: the nose pointing `out` (unit), still for 1 s.
    Park {
        c: [f64; 2],
        half: [f64; 2],
        out: [f64; 2],
    },
}

/// One challenge: its key (`--at yard-KEY`), its label, its entry line (crossing it
/// moves the run on to it, past any challenge left behind) and its checks in order.
#[derive(Clone, Debug)]
pub struct Challenge {
    pub key: &'static str,
    pub label: &'static str,
    pub entry: [[f64; 2]; 2],
    pub checks: Vec<Check>,
    /// The start point before it (x, z) and the yaw to face.
    pub start: [f64; 2],
    pub yaw: f64,
}

/// The yard: its ground, cones, painted lines, parked cars and challenges.
#[derive(Clone, Debug)]
pub struct TestYard {
    pub area: Area,
    pub cones: Vec<[f64; 2]>,
    pub lines: Vec<([f64; 2], [f64; 2])>,
    /// Parked cars: centre and the yaw of the nose (radians about Y, 0 = +X).
    pub parked: Vec<([f64; 2], f64)>,
    /// The start box (x0, x1, z0, z1): the run starts when the car leaves it.
    pub start_box: [f64; 4],
    /// The start line (the start box's exit edge) and the finish line (the mouth of the
    /// gap between the parked cars), both painted chequered (`circuit_view::chequer`),
    /// not in `lines`.
    pub start_line: [[f64; 2]; 2],
    pub finish_line: [[f64; 2]; 2],
    pub challenges: Vec<Challenge>,
    /// The wet pad's centre and the cone ring's radius (for the tests).
    #[cfg_attr(not(test), allow(dead_code))]
    pub pad: ([f64; 2], f64),
    /// Labels painted before the challenges: (centre, heading of the reader, text).
    pub labels: Vec<([f64; 2], f64, &'static str)>,
}

/// Yaw facing the direction (dx, dz) (turns +X towards −Z).
pub fn yaw_of(dx: f64, dz: f64) -> f64 {
    (-dz).atan2(dx)
}

/// Asphalt: rigid, the reference dry surface.
pub fn asphalt() -> Ground {
    Ground::rigid(1.0)
}

/// The rectangle's outline as four lines.
fn rect_lines(l: &mut Vec<([f64; 2], [f64; 2])>, x0: f64, x1: f64, z0: f64, z1: f64) {
    l.push(([x0, z0], [x1, z0]));
    l.push(([x1, z0], [x1, z1]));
    l.push(([x1, z1], [x0, z1]));
    l.push(([x0, z1], [x0, z0]));
}

impl TestYard {
    /// The yard, built once (it never changes while the game runs).
    pub fn shared() -> &'static TestYard {
        static Y: std::sync::OnceLock<TestYard> = std::sync::OnceLock::new();
        Y.get_or_init(TestYard::new)
    }

    pub fn new() -> TestYard {
        let mut pieces = Vec::new();
        let mut cones = Vec::new();
        let mut lines = Vec::new();
        let mut ch = Vec::new();
        let mut labels = Vec::new();
        let south = yaw_of(0.0, 1.0);
        let west = yaw_of(-1.0, 0.0);
        let east = yaw_of(1.0, 0.0);
        let xg = 0.5 * (GATE_X[0] + GATE_X[1]);

        // 1. Start box inside the gate, facing south.
        let start_box = [xg - 3.0, xg + 3.0, 66.0, 72.0];
        // Its sides painted plain, but the exit edge (south): that is the start line,
        // chequered.
        let [bx0, bx1, bz0, bz1] = start_box;
        lines.extend([
            ([bx0, bz0], [bx1, bz0]),
            ([bx0, bz0], [bx0, bz1]),
            ([bx1, bz0], [bx1, bz1]),
        ]);
        let start_line = [[bx0, bz1], [bx1, bz1]];
        labels.push(([xg, 64.0], south, "START"));
        ch.push(Challenge {
            key: "start",
            label: "START BOX",
            entry: [[start_box[0], 72.0], [start_box[1], 72.0]],
            checks: vec![],
            start: [xg, 69.0],
            yaw: south,
        });

        // 2. Slalom: four cones 15 m apart on a line south, 6 m west of the gate's middle
        //    (the gates to pass on then end 6 m short of the Scrub Loop's ground); passed
        //    right, left, right, left (each cone's gate runs from it 5 m out to the side
        //    to pass on).
        let slalom_x = xg - 6.0;
        let mut checks = Vec::new();
        for k in 0..4 {
            let z = 88.0 + 15.0 * k as f64;
            let c = [slalom_x, z];
            cones.push(c);
            // Heading south, the right is −x.
            let side = if k % 2 == 0 { -1.0 } else { 1.0 };
            checks.push(Check::Gate {
                a: c,
                b: [slalom_x + side * 5.0, z],
            });
            lines.push(([slalom_x - 0.4, z], [slalom_x + 0.4, z]));
        }
        labels.push(([slalom_x, 80.0], south, "SLALOM"));
        ch.push(Challenge {
            key: "slalom",
            label: "SLALOM",
            entry: [[slalom_x - 6.0, 82.0], [slalom_x + 6.0, 82.0]],
            checks,
            start: [xg, 74.0],
            yaw: south,
        });

        // 3. The wet pad: a square of wet asphalt, a ring of 16 cones on it with gaps to
        //    the north (in) and west (out); one lap inside the ring.
        let pc = [78.0, 170.0];
        let ring = 14.0;
        let half = 18.0;
        pieces.push(Piece::grid(
            "yard-wet-pad",
            Kind::Course,
            Look::WetAsphalt,
            Ground::rigid(WET_MU),
            vec![pc[0] - half, pc[0] + half],
            vec![pc[1] - half, pc[1] + half],
            vec![0.0; 4],
            None,
            None,
        ));
        for k in 0..20 {
            let a = k as f64 / 20.0 * std::f64::consts::TAU;
            // Gaps: north (a = 3π/2, k 15) and west (a = π, k 10).
            if k == 15 || k == 10 {
                continue;
            }
            cones.push([pc[0] + ring * a.cos(), pc[1] + ring * a.sin()]);
        }
        labels.push(([pc[0], pc[1] - ring - 2.5], south, "WET PAD"));
        ch.push(Challenge {
            key: "wet-pad",
            label: "WET PAD LAP",
            entry: [[pc[0] - 4.0, pc[1] - ring], [pc[0] + 4.0, pc[1] - ring]],
            checks: vec![Check::Round {
                c: pc,
                r: ring + 1.0,
            }],
            start: [pc[0] + 6.0, pc[1] - ring - 12.0],
            yaw: yaw_of(-0.4, 1.0),
        });

        // 4. Drift exit: out through the west gap, then a two-cone gate 4 m wide set at
        //    45° to the way out, 8 m beyond the ring.
        let gc = [pc[0] - ring - 8.0, pc[1] - 3.0];
        let (d, hw) = (std::f64::consts::FRAC_1_SQRT_2, 2.0);
        let (ga, gb) = (
            [gc[0] - hw * d, gc[1] - hw * d],
            [gc[0] + hw * d, gc[1] + hw * d],
        );
        cones.extend([ga, gb]);
        ch.push(Challenge {
            key: "drift-gate",
            label: "DRIFT EXIT",
            entry: [
                [pc[0] - ring - 1.0, pc[1] - 4.0],
                [pc[0] - ring - 1.0, pc[1] + 4.0],
            ],
            checks: vec![Check::Gate { a: ga, b: gb }],
            start: [pc[0], pc[1]],
            yaw: west,
        });

        // 5. Three offset gates west, 3 m wide, 15 m apart, set off the line alternately.
        let mut checks = Vec::new();
        let zl = pc[1] - 3.0;
        for k in 0..3 {
            let x = 38.0 - 15.0 * k as f64;
            let off = if k % 2 == 0 { -2.5 } else { 2.5 };
            let (a, b) = ([x, zl + off - 1.5], [x, zl + off + 1.5]);
            cones.extend([a, b]);
            checks.push(Check::Gate { a, b });
        }
        labels.push(([44.5, zl], west, "GATES"));
        ch.push(Challenge {
            key: "gates",
            label: "OFFSET GATES",
            entry: [[43.0, zl - 6.0], [43.0, zl + 6.0]],
            checks,
            start: [50.5, zl],
            yaw: west,
        });

        // 6. Stop box west: 5 m long, 4 m wide; stop with the nose inside it.
        let (bx0, bx1) = (-10.0, -5.0);
        rect_lines(&mut lines, bx0, bx1, zl - 2.0, zl + 2.0);
        labels.push(([bx1 + 4.0, zl], west, "STOP"));
        ch.push(Challenge {
            key: "stop-box",
            label: "STOP BOX",
            entry: [[bx1 + 8.0, zl - 6.0], [bx1 + 8.0, zl + 6.0]],
            checks: vec![Check::StopBox {
                far: [[bx0, zl - 2.0], [bx0, zl + 2.0]],
                near: [[bx1, zl - 2.0], [bx1, zl + 2.0]],
            }],
            start: [bx1 + 15.0, zl],
            yaw: west,
        });

        // 7. A full turn round a single cone.
        let one = [-30.0, zl];
        cones.push(one);
        ch.push(Challenge {
            key: "turn",
            label: "FULL TURN",
            entry: [[bx0 - 4.0, zl - 6.0], [bx0 - 4.0, zl + 6.0]],
            checks: vec![Check::Round { c: one, r: 12.0 }],
            start: [bx0 - 2.0, zl],
            yaw: west,
        });

        // 8. Figure of eight round two cones 16 m apart, south of the single cone.
        let eight = [[-38.0, 196.0], [-22.0, 196.0]];
        cones.extend(eight);
        labels.push(([-30.0, 186.0], south, "EIGHT"));
        ch.push(Challenge {
            key: "eight",
            label: "FIGURE OF EIGHT",
            entry: [[-40.0, 186.0], [-20.0, 186.0]],
            checks: vec![Check::Eight { c: eight, r: 12.0 }],
            start: [-30.0, 180.0],
            yaw: south,
        });

        // 9. Hill start: a 12 % ramp east, 7 m wide (square sides over 2 cm, as the
        //    training ramps), a stop line half way up the slope.
        let zr = 222.0;
        let (foot, ease, run, top) = (-24.0, 1.0, 12.0, 6.0);
        let g = RAMP_GRADE;
        let peak = g * (ease + run);
        let along = [
            (foot, 0.0),
            (foot + ease, 0.5 * g * ease),
            (foot + ease + run, 0.5 * g * ease + g * run),
            (foot + 2.0 * ease + run, peak),
            (foot + 2.0 * ease + run + top, peak),
            (foot + 3.0 * ease + run + top, peak - 0.5 * g * ease),
            (foot + 3.0 * ease + 2.0 * run + top, 0.5 * g * ease),
            (foot + 4.0 * ease + 2.0 * run + top, 0.0),
        ];
        let rh = 3.5;
        let across = [
            (zr - rh - FACE, 0.0),
            (zr - rh, 1.0),
            (zr + rh, 1.0),
            (zr + rh + FACE, 0.0),
        ];
        let mut h = Vec::new();
        for (_, a) in along {
            for (_, b) in across {
                h.push(a * b);
            }
        }
        let ramp_end = along[7].0;
        pieces.push(Piece::grid(
            "yard-ramp",
            Kind::Course,
            Look::Asphalt,
            asphalt(),
            along.iter().map(|p| p.0).collect(),
            across.iter().map(|p| p.0).collect(),
            h,
            None,
            None,
        ));
        let stop_x = foot + ease + 0.5 * run;
        lines.push(([stop_x, zr - rh + 0.3], [stop_x, zr + rh - 0.3]));
        labels.push(([foot - 4.0, zr], east, "HILL START"));
        ch.push(Challenge {
            key: "hill-start",
            label: "HILL START",
            entry: [[foot - 2.0, zr - rh], [foot - 2.0, zr + rh]],
            checks: vec![
                Check::StopLine {
                    a: [stop_x, zr - rh],
                    b: [stop_x, zr + rh],
                    depth: 1.5,
                },
                Check::Gate {
                    a: [foot + 2.0 * ease + run + 1.0, zr - rh],
                    b: [foot + 2.0 * ease + run + 1.0, zr + rh],
                },
            ],
            start: [foot - 12.0, zr],
            yaw: east,
        });

        // 10. Reverse into the gap between two parked cars, the finish: bays 3.0 m wide
        //     south of the line past the ramp, the cars' noses south.
        let bay_w = 3.0;
        let bz = [zr + 6.0, zr + 11.5];
        let gx = ramp_end + 16.0;
        for k in -2..=2 {
            let x = gx + (k as f64 - 0.5) * bay_w;
            lines.push(([x, bz[0]], [x, bz[1]]));
        }
        lines.push(([gx - 2.5 * bay_w, bz[1]], [gx + 1.5 * bay_w, bz[1]]));
        let parked = vec![
            ([gx - bay_w, 0.5 * (bz[0] + bz[1]) + 0.2], south),
            ([gx + bay_w, 0.5 * (bz[0] + bz[1]) + 0.2], south),
        ];
        // The finish line, chequered: across the mouth of the gap between the two.
        let finish_line = [[gx - 0.5 * bay_w, bz[0]], [gx + 0.5 * bay_w, bz[0]]];
        labels.push(([gx, bz[0] - 2.0], west, "PARK"));
        ch.push(Challenge {
            key: "park",
            label: "REVERSE PARK",
            entry: [[ramp_end + 1.0, zr - 6.0], [ramp_end + 1.0, zr + 6.0]],
            checks: vec![Check::Park {
                c: [gx, 0.5 * (bz[0] + bz[1])],
                half: [0.5 * bay_w, 0.5 * (bz[1] - bz[0])],
                out: [0.0, -1.0],
            }],
            start: [ramp_end + 3.0, zr],
            yaw: east,
        });

        TestYard {
            area: Area::with_pieces(pieces, BOUNDS, asphalt(), Look::Asphalt),
            cones,
            lines,
            parked,
            start_box,
            start_line,
            finish_line,
            challenges: ch,
            pad: (pc, ring),
            labels,
        }
    }

    /// Named start points: "yard" (in the start box, facing south) and "yard-KEY"
    /// before each challenge after the start box (one name for each place: the start
    /// box's is "yard").
    pub fn start(&self, name: &str) -> Option<([f64; 2], f64)> {
        let name = name.trim().to_ascii_lowercase();
        let key = if name == "yard" {
            "start"
        } else {
            name.strip_prefix("yard-").filter(|k| *k != "start")?
        };
        self.challenges
            .iter()
            .find(|c| c.key == key)
            .map(|c| (c.start, c.yaw))
    }

    pub fn start_names(&self) -> Vec<String> {
        std::iter::once("yard".to_string())
            .chain(
                self.challenges
                    .iter()
                    .filter(|c| c.key != "start")
                    .map(|c| format!("yard-{}", c.key)),
            )
            .collect()
    }
}

/// The intended way round the yard, for the faint guide marks on the asphalt and the
/// plan on the board beside the start box (drawing only): built from the challenges' own entry
/// lines and checks, so it follows the course when the layout changes.
#[derive(Clone, Debug)]
pub struct Guide {
    /// Forward, from the start box to the pull-up point past the parking gap: a smooth
    /// line through every point (centripetal Catmull-Rom), about every 0.4 m.
    pub fwd: Vec<[f64; 2]>,
    /// The reverse into the gap, from the pull-up point.
    pub rev: Vec<[f64; 2]>,
    /// Where the car's reference point stops, and the way it faces there (the stop box,
    /// the hill start's line; see `nose_reach`): the marks are darker for some metres
    /// before them.
    pub stops: Vec<([f64; 2], [f64; 2])>,
    /// Arrows where the way is not plain from the path alone (which way round the wet
    /// pad, the full turn and each loop of the eight; the approach past the parking gap
    /// and the reverse into it): a point on the way, the unit direction of travel there
    /// (from the shape the path is built on, not read back from the line), and whether
    /// the car is reversing.
    pub arrows: Vec<GuideArrow>,
}

#[derive(Clone, Copy, Debug)]
pub struct GuideArrow {
    pub at: [f64; 2],
    pub dir: [f64; 2],
    pub reverse: bool,
}

fn unit(a: [f64; 2]) -> [f64; 2] {
    let l = len(a).max(1e-12);
    [a[0] / l, a[1] / l]
}

/// The farthest any car's nose reaches ahead of its reference point (the chassis frame's
/// origin, which the guide's line follows) [m]: from each car's own contact outline, as
/// the timing finds the nose (`course_run::observe`). A stop is placed for this nose, so
/// a shorter car stops with its nose a little further back, still inside.
pub fn nose_reach() -> f64 {
    crate::cars::CarKind::ALL
        .iter()
        .flat_map(|k| k.shape().pieces.iter().map(|p| p.1))
        .fold(f64::MIN, f64::max)
}

fn mid(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])]
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn len(a: [f64; 2]) -> f64 {
    a[0].hypot(a[1])
}

/// Points round the circle (`c`, `r`) once, entered on the tangent from `from` (the way
/// round that tangent gives) and left on the tangent towards `to`, every 10°. The
/// radius closes in by `SPIRAL` of itself over the lap, so the way out runs inside the
/// way in instead of over it (one crossing, readable on the board). Returns the start
/// angle and the way round (+1: the angle grows).
/// The lap's closing in, a share of the radius over one lap (a drawing choice).
const SPIRAL: f64 = 0.25;

/// The point of `circle_round`'s lap at angle `a` (started at `a0`, way round `s`).
fn spiral_at(c: [f64; 2], r: f64, a0: f64, s: f64, a: f64) -> [f64; 2] {
    let rad = r * (1.0 - SPIRAL * (s * (a - a0)) / TAU);
    [c[0] + rad * a.cos(), c[1] + rad * a.sin()]
}

fn circle_round(
    p: &mut Vec<[f64; 2]>,
    from: [f64; 2],
    c: [f64; 2],
    r: f64,
    to: [f64; 2],
) -> (f64, f64) {
    let circ = |a: f64| [c[0] + r * a.cos(), c[1] + r * a.sin()];
    let d = sub(from, c);
    let (phi, dl) = (d[1].atan2(d[0]), len(d).max(r + 0.1));
    // The tangent point at phi + alpha runs round with the angle growing.
    let a0 = phi + (r / dl).acos();
    // Its way round: the tangent there points away from `from`.
    let t = [-a0.sin(), a0.cos()];
    let into = sub(circ(a0), from);
    let s = if t[0] * into[0] + t[1] * into[1] >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let a0 = if s > 0.0 { a0 } else { phi - (r / dl).acos() };
    let step = s * 10f64.to_radians();
    let start = a0;
    let at = |a: f64| spiral_at(c, r, start, s, a);
    let mut a = a0;
    for _ in 0..36 {
        p.push(at(a));
        a += step;
    }
    // On until the tangent points at `to`.
    for _ in 0..36 {
        p.push(at(a));
        let t = [-s * a.sin(), s * a.cos()];
        let w = sub(to, at(a));
        if (t[0] * w[0] + t[1] * w[1]) / len(w).max(1e-9) > 0.985 {
            break;
        }
        a += step;
    }
    (start, s)
}

/// Centripetal Catmull-Rom through `p`, a point about every `step` m.
fn spline(p: &[[f64; 2]], step: f64) -> Vec<[f64; 2]> {
    let mut q: Vec<[f64; 2]> = Vec::new();
    for &v in p {
        if q.last().is_none_or(|&l| len(sub(v, l)) > 0.3) {
            q.push(v);
        }
    }
    if q.len() < 2 {
        return q;
    }
    let n = q.len();
    let get = |i: isize| -> [f64; 2] {
        if i < 0 {
            let d = sub(q[0], q[1]);
            [q[0][0] + d[0], q[0][1] + d[1]]
        } else if i as usize >= n {
            let d = sub(q[n - 1], q[n - 2]);
            [q[n - 1][0] + d[0], q[n - 1][1] + d[1]]
        } else {
            q[i as usize]
        }
    };
    let mut out = vec![q[0]];
    for i in 0..n - 1 {
        let (p0, p1, p2, p3) = (get(i as isize - 1), q[i], q[i + 1], get(i as isize + 2));
        let kt = |a: [f64; 2], b: [f64; 2]| len(sub(b, a)).sqrt().max(1e-6);
        let (t1, t2, t3) = (kt(p0, p1), kt(p1, p2), kt(p2, p3));
        let (t0, t1, t2, t3) = (0.0, t1, t1 + t2, t1 + t2 + t3);
        let lerp = |a: [f64; 2], b: [f64; 2], ta: f64, tb: f64, t: f64| {
            let u = (t - ta) / (tb - ta);
            [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u]
        };
        let m = (len(sub(p2, p1)) / step).ceil().max(1.0) as usize;
        for j in 1..=m {
            let t = t1 + (t2 - t1) * j as f64 / m as f64;
            let a1 = lerp(p0, p1, t0, t1, t);
            let a2 = lerp(p1, p2, t1, t2, t);
            let a3 = lerp(p2, p3, t2, t3, t);
            let b1 = lerp(a1, a2, t0, t2, t);
            let b2 = lerp(a2, a3, t1, t3, t);
            out.push(lerp(b1, b2, t1, t2, t));
        }
    }
    out
}

impl TestYard {
    /// The intended way round (`Guide`), from the challenges' data: each entry line's
    /// middle, then each check (a gate's middle; once round a cone inside the check's
    /// radius; a figure of eight about the two cones; into the stop box; up to the stop
    /// line and on), and past the parking gap to reverse into it.
    pub fn guide(&self) -> Guide {
        let sb = self.start_box;
        let home = [0.5 * (sb[0] + sb[1]), 0.5 * (sb[2] + sb[3])];
        let mut p = vec![home];
        let (mut stops, mut rev, mut arrows) = (Vec::new(), Vec::new(), Vec::new());
        let reach = nose_reach();
        let fwd_arrow = |at: [f64; 2], d: [f64; 2]| GuideArrow {
            at,
            dir: unit(d),
            reverse: false,
        };
        // The next point the way goes to after challenge `i`'s checks.
        let next_entry = |i: usize| -> [f64; 2] {
            self.challenges
                .get(i + 1)
                .map(|c| mid(c.entry[0], c.entry[1]))
                .unwrap_or(home)
        };
        for (i, ch) in self.challenges.iter().enumerate().skip(1) {
            p.push(mid(ch.entry[0], ch.entry[1]));
            for c in &ch.checks {
                match *c {
                    Check::Gate { a, b } => {
                        // A gate between two cones is met square: through points 3 m
                        // before and after its middle along its normal, the way the car
                        // comes (the slalom's gates run out from one cone: their middle).
                        let m = mid(a, b);
                        if self.cones.contains(&a) && self.cones.contains(&b) {
                            let n = unit([-(b[1] - a[1]), b[0] - a[0]]);
                            let w = sub(m, *p.last().unwrap());
                            let k = if n[0] * w[0] + n[1] * w[1] >= 0.0 {
                                3.0
                            } else {
                                -3.0
                            };
                            p.push([m[0] - n[0] * k, m[1] - n[1] * k]);
                            p.push(m);
                            p.push([m[0] + n[0] * k, m[1] + n[1] * k]);
                        } else {
                            p.push(m);
                        }
                    }
                    Check::Round { c, r } => {
                        // (5 m inside the check's radius: inside the wet pad's ring of
                        // cones, clear of the single cone.)
                        let from = *p.last().unwrap();
                        let rr = r - 5.0;
                        let (a0, s) = circle_round(&mut p, from, c, rr, next_entry(i));
                        // Two arrows on the way round, a third and two thirds of a lap in.
                        for k in [1.0, 2.0] {
                            let a = a0 + s * k * TAU / 3.0;
                            let at = |a: f64| spiral_at(c, rr, a0, s, a);
                            arrows.push(fwd_arrow(at(a), sub(at(a + s * 1e-4), at(a - s * 1e-4))));
                        }
                    }
                    Check::Eight { c, .. } => {
                        // A lemniscate on the two cones' axis, its loops' ends twice
                        // the cones' half spacing out (each cone inside its loop).
                        let m = mid(c[0], c[1]);
                        let ax = sub(c[1], c[0]);
                        let h = 0.5 * len(ax);
                        let u = [ax[0] / (2.0 * h), ax[1] / (2.0 * h)];
                        let v = [-u[1], u[0]];
                        let a = 2.0 * h;
                        let at = |t: f64| {
                            let s = 1.0 + t.sin() * t.sin();
                            let (x, z) = (a * t.cos() / s, a * t.sin() * t.cos() / s);
                            [m[0] + x * u[0] + z * v[0], m[1] + x * u[1] + z * v[1]]
                        };
                        let t0 = std::f64::consts::FRAC_PI_2;
                        for k in 0..=72 {
                            p.push(at(t0 + k as f64 / 72.0 * TAU));
                        }
                        // Two arrows on each loop (the derivative of the shape, by a
                        // small difference).
                        for f in [0.15, 0.35, 0.65, 0.85] {
                            let t = t0 + f * TAU;
                            arrows.push(fwd_arrow(at(t), sub(at(t + 1e-4), at(t - 1e-4))));
                        }
                    }
                    Check::StopBox { far, near } => {
                        // The nose at the box's middle.
                        let (n0, f0) = (mid(near[0], near[1]), mid(far[0], far[1]));
                        let d = unit(sub(f0, n0));
                        let nose = mid(n0, f0);
                        let s = [nose[0] - d[0] * reach, nose[1] - d[1] * reach];
                        p.push(s);
                        stops.push((s, d));
                    }
                    Check::StopLine { a, b, depth } => {
                        // Stopped short of the line by half the depth allowed.
                        let m = mid(a, b);
                        let from = *p.last().unwrap();
                        let d = sub(m, from);
                        let l = len(d).max(1e-9);
                        // The longest-nosed car's nose a third of the allowed depth
                        // short of the line (the shortest's then about 1.3 m short).
                        let d = [d[0] / l, d[1] / l];
                        let k = depth / 3.0 + reach;
                        let s = [m[0] - d[0] * k, m[1] - d[1] * k];
                        p.push(s);
                        stops.push((s, d));
                    }
                    Check::Park { c, half, out } => {
                        // On past the gap's mouth along the way the car came, then back
                        // into the gap on a curve, the nose ending `out`.
                        let from = *p.last().unwrap();
                        let mouth = [
                            c[0] + out[0] * (half[1] + 4.0),
                            c[1] + out[1] * (half[1] + 4.0),
                        ];
                        let side = [-out[1], out[0]];
                        let w = sub(mouth, from);
                        let sg = if side[0] * w[0] + side[1] * w[1] >= 0.0 {
                            1.0
                        } else {
                            -1.0
                        };
                        // Past it on a lane 9 m out from the bay's middle (clear of the
                        // label painted before the gap), then back from the lane.
                        let lane = [c[0] + out[0] * 9.0, c[1] + out[1] * 9.0];
                        let along =
                            |k: f64| [lane[0] + sg * side[0] * k, lane[1] + sg * side[1] * k];
                        let pull = along(7.0);
                        p.push(along(-4.0));
                        p.push(pull);
                        let mouth_in = [c[0] + out[0] * half[1], c[1] + out[1] * half[1]];
                        rev = spline(&[pull, along(2.5), mouth, mouth_in, c], 0.4);
                        // On past the gap, then back into it.
                        let on = [sg * side[0], sg * side[1]];
                        arrows.push(fwd_arrow(along(-2.0), on));
                        arrows.push(fwd_arrow(along(4.5), on));
                        let k = rev.len() / 2;
                        arrows.push(GuideArrow {
                            at: rev[k],
                            dir: unit(sub(rev[k + 1], rev[k - 1])),
                            reverse: true,
                        });
                    }
                }
            }
        }
        Guide {
            fwd: spline(&p, 0.4),
            rev,
            stops,
            arrows,
        }
    }
}

impl Default for TestYard {
    fn default() -> Self {
        TestYard::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
        a[0] * b[0] + a[1] * b[1]
    }

    /// Whether the polyline crosses the segment a-b.
    fn crosses(path: &[[f64; 2]], a: [f64; 2], b: [f64; 2]) -> bool {
        let side = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
            (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
        };
        path.windows(2).any(|w| {
            side(a, b, w[0]) * side(a, b, w[1]) <= 0.0
                && side(w[0], w[1], a) * side(w[0], w[1], b) <= 0.0
        })
    }

    /// The angle the polyline turns about `c` while within `r` of it.
    fn wound(path: &[[f64; 2]], c: [f64; 2], r: f64) -> f64 {
        path.windows(2)
            .filter(|w| len(sub(w[0], c)) < r && len(sub(w[1], c)) < r)
            .map(|w| {
                let (p, q) = (sub(w[0], c), sub(w[1], c));
                (p[0] * q[1] - p[1] * q[0]).atan2(p[0] * q[0] + p[1] * q[1])
            })
            .sum()
    }

    /// The guide marks follow the course's own checks: through every gate, once round
    /// each turn, both ways round the eight, to the stops and into the parking box.
    #[test]
    fn the_guide_does_what_the_challenges_ask() {
        let y = TestYard::new();
        let g = y.guide();
        for ch in &y.challenges[1..] {
            assert!(
                crosses(&g.fwd, ch.entry[0], ch.entry[1]),
                "{} entry",
                ch.key
            );
            for c in &ch.checks {
                match *c {
                    Check::Gate { a, b } => assert!(crosses(&g.fwd, a, b), "{} gate", ch.key),
                    Check::Round { c, r } => {
                        assert!(wound(&g.fwd, c, r).abs() > TAU - 0.1, "{} round", ch.key)
                    }
                    Check::Eight { c, .. } => {
                        // The way passes the crossing three times: the two parts
                        // between go round one cone each (closed loops).
                        let m = mid(c[0], c[1]);
                        let near: Vec<usize> = (0..g.fwd.len())
                            .filter(|&i| len(sub(g.fwd[i], m)) < 0.5)
                            .collect();
                        let mut pass = vec![near[0]];
                        for &i in &near[1..] {
                            if i > pass.last().unwrap() + 20 {
                                pass.push(i);
                            }
                        }
                        assert!(pass.len() >= 3, "{pass:?}");
                        let one = &g.fwd[pass[0]..=pass[1]];
                        let two = &g.fwd[pass[1]..=pass[2]];
                        let (a, b) = (wound(one, c[0], 1e9), wound(two, c[1], 1e9));
                        let (a, b) = if a.abs() > PI {
                            (a, b)
                        } else {
                            (wound(two, c[0], 1e9), wound(one, c[1], 1e9))
                        };
                        assert!(a.abs() > TAU - 0.5 && b.abs() > TAU - 0.5, "eight {a} {b}");
                        assert!(a * b < 0.0, "eight: one way round each");
                    }
                    Check::StopBox { far, near } => {
                        // Every car's nose inside the box, at the guide's stop.
                        let (st, d) = g.stops[0];
                        let (n0, f0) = (mid(near[0], near[1]), mid(far[0], far[1]));
                        for k in crate::cars::CarKind::ALL {
                            let r = k
                                .shape()
                                .pieces
                                .iter()
                                .map(|p| p.1)
                                .fold(f64::MIN, f64::max);
                            let nose = [st[0] + d[0] * r, st[1] + d[1] * r];
                            let a = dot(sub(nose, n0), d);
                            assert!(
                                a > 0.3 && a < dot(sub(f0, n0), d) - 0.3,
                                "{k:?} stop box {a}"
                            );
                        }
                    }
                    Check::StopLine { a, b, depth } => {
                        // Every car's nose short of the line, within the depth.
                        let (st, d) = g.stops[1];
                        for k in crate::cars::CarKind::ALL {
                            let r = k
                                .shape()
                                .pieces
                                .iter()
                                .map(|p| p.1)
                                .fold(f64::MIN, f64::max);
                            let nose = [st[0] + d[0] * r, st[1] + d[1] * r];
                            let short = dot(sub(mid(a, b), nose), d);
                            assert!(
                                short > 0.2 && short < depth - 0.15,
                                "{k:?} stop line {short}"
                            );
                        }
                    }
                    Check::Park { c, half, .. } => {
                        let end = *g.rev.last().unwrap();
                        assert!((end[0] - c[0]).abs() < half[0] && (end[1] - c[1]).abs() < half[1]);
                    }
                }
            }
        }
        assert_eq!(g.stops.len(), 2);
        // A car on the marks clears every cone: half its track (the marks' 0.72 m) and
        // 0.5 m.
        for c in &y.cones {
            for p in g.fwd.iter().chain(&g.rev) {
                assert!(
                    len(sub(*p, *c)) > 1.22,
                    "{p:?} passes {c:?} at {}",
                    len(sub(*p, *c))
                );
            }
        }
        // Every arrow lies on the way it marks and points along it.
        assert!(g.arrows.len() >= 10);
        for a in &g.arrows {
            let path = if a.reverse { &g.rev } else { &g.fwd };
            let i = (1..path.len() - 1)
                .min_by(|&i, &j| len(sub(path[i], a.at)).total_cmp(&len(sub(path[j], a.at))))
                .unwrap();
            assert!(len(sub(path[i], a.at)) < 0.6, "{a:?} off the way");
            let t = unit(sub(path[i + 1], path[i - 1]));
            assert!(
                t[0] * a.dir[0] + t[1] * a.dir[1] > 0.9,
                "{a:?} against the way"
            );
        }
    }
}
