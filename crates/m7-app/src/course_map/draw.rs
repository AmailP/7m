//! The course drawn over the map's view: its ways, lines, cones and kilometres laid on the
//! ground (`Course`), projected through the camera (`Lens`) and painted flat with egui. They
//! show through hills and houses: the course is always found.
//!
//! A point takes the ground's height the first time that ground is in memory, and keeps it;
//! until then it has the height of the nearest point along its line that has one.

use crate::road_course::{Path, Resolved, BOX_SIDE};
use bevy::math::{DQuat, DVec3};
use bevy_egui::egui;
use egui::{pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke};

/// The longest step between two points of a drawn line [m] (a choice: the ground of a
/// street followed to the eye).
const STEP: f64 = 8.0;
/// The lines lie this far over the ground [m].
const LIFT: f64 = 0.5;
/// What is nearer to the camera's plane than this is cut off [m].
const NEAR: f64 = 0.3;
/// Heights are read this near the view's place [m]: within what the store keeps round it
/// (`world_store::TILE_WANT`, 2 km).
const READ_NEAR: f64 = 1900.0;
/// Heights read in one frame at most.
const READS: usize = 1500;
/// Half the length of a kilometre's tick across the way [m].
const TICK: f64 = 6.0;

/// The size of a line's words [points].
const LINE: f32 = 16.0;

const WAY: Color32 = Color32::from_rgb(255, 200, 40);
const OTHER: Color32 = Color32::from_rgb(70, 220, 255);
const LIMIT: Color32 = Color32::from_rgba_premultiplied(150, 145, 130, 150);
const CONE: Color32 = Color32::from_rgb(255, 120, 20);
pub const GREEN: Color32 = Color32::from_rgb(90, 230, 110);
pub const WHITE: Color32 = Color32::from_rgb(250, 250, 250);
const EDGE: Color32 = Color32::from_rgb(25, 20, 15);
const PLATE: Color32 = Color32::from_rgba_premultiplied(8, 10, 16, 200);

/// The map's camera as it projects: world metres to the screen's points.
#[derive(Clone, Copy, Debug)]
pub struct Lens {
    eye: DVec3,
    to_cam: DQuat,
    /// The tangent of half the vertical angle of view, and the view's width by its height.
    tan: f64,
    aspect: f64,
    pub rect: Rect,
}

impl Lens {
    pub fn new(eye: DVec3, rot: DQuat, fov_y: f64, aspect: f64, rect: Rect) -> Lens {
        Lens {
            eye,
            to_cam: rot.inverse(),
            tan: (0.5 * fov_y).tan(),
            aspect,
            rect,
        }
    }

    fn cam(&self, p: [f64; 3]) -> DVec3 {
        self.to_cam * (DVec3::from(p) - self.eye)
    }

    /// Where a point in the camera's axes (before it: z < 0) is on the screen.
    fn screen(&self, c: DVec3) -> Pos2 {
        let x = c.x / (-c.z * self.tan * self.aspect);
        let y = c.y / (-c.z * self.tan);
        let half = 0.5 * self.rect.size();
        self.rect.center() + vec2(x as f32 * half.x, -y as f32 * half.y)
    }

    /// The world point `p` on the screen (`None`: beside or behind the camera).
    pub fn point(&self, p: [f64; 3]) -> Option<Pos2> {
        let c = self.cam(p);
        (c.z <= -NEAR).then(|| self.screen(c))
    }

    /// The straight line from `a` to `b` on the screen: what of it is before the camera and
    /// may touch the view.
    fn line(&self, a: DVec3, b: DVec3) -> Option<[Pos2; 2]> {
        let (a, b) = clip_near(a, b)?;
        let (a, b) = (self.screen(a), self.screen(b));
        let seen = Rect::from_two_pos(a, b).intersects(self.rect.expand(20.0));
        seen.then_some([a, b])
    }
}

/// What of the straight line from `a` to `b` (in the camera's axes, looking along −z) is
/// beyond the near plane.
fn clip_near(a: DVec3, b: DVec3) -> Option<(DVec3, DVec3)> {
    let before = |p: DVec3| p.z <= -NEAR;
    let at = || a + (b - a) * ((-NEAR - a.z) / (b.z - a.z));
    match (before(a), before(b)) {
        (true, true) => Some((a, b)),
        (true, false) => Some((a, at())),
        (false, true) => Some((at(), b)),
        (false, false) => None,
    }
}

/// A line on the ground, its points at most `STEP` apart; an unread height is NaN.
struct Laid {
    pts: Vec<[f64; 2]>,
    y: Vec<f64>,
    unread: usize,
    /// The heights it is drawn at (`heights`), kept until one is read; empty while none is.
    drawn: Vec<f64>,
}

impl Laid {
    fn new(line: &[[f64; 2]]) -> Laid {
        let mut pts: Vec<[f64; 2]> = Vec::new();
        for w in line.windows(2) {
            let (a, b) = (w[0], w[1]);
            let n = ((b[0] - a[0]).hypot(b[1] - a[1]) / STEP).ceil().max(1.0) as usize;
            let part = |k: usize| {
                let f = k as f64 / n as f64;
                [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])]
            };
            pts.extend((0..n).map(part));
        }
        pts.extend(line.last());
        Laid::points(pts)
    }

    fn points(pts: Vec<[f64; 2]>) -> Laid {
        Laid {
            y: vec![f64::NAN; pts.len()],
            unread: pts.len(),
            drawn: Vec::new(),
            pts,
        }
    }

    /// Reads the heights not had yet near `at`, at most `budget` of them, and has what it is
    /// drawn at follow.
    fn read(&mut self, at: [f64; 2], budget: &mut usize, h: &impl Fn([f64; 2]) -> Option<f64>) {
        let before = self.unread;
        if before == 0 {
            return;
        }
        for (p, y) in self.pts.iter().zip(&mut self.y) {
            if *budget == 0 {
                break;
            }
            if !y.is_nan() || (p[0] - at[0]).hypot(p[1] - at[1]) > READ_NEAR {
                continue;
            }
            *budget -= 1;
            if let Some(v) = h(*p) {
                *y = v;
                self.unread -= 1;
            }
        }
        if self.unread != before {
            self.drawn = self.heights().unwrap_or_default();
        }
    }

    /// Every point's height, an unread one's the nearest along the line that has one
    /// (`None`: none has).
    fn heights(&self) -> Option<Vec<f64>> {
        let mut out = self.y.clone();
        if self.unread == 0 {
            return Some(out);
        }
        let known: Vec<usize> = (0..out.len()).filter(|&i| !out[i].is_nan()).collect();
        let (&first, _) = known.split_first()?;
        let mut k = 0;
        for i in 0..out.len() {
            while k + 1 < known.len() && known[k + 1].abs_diff(i) < known[k].abs_diff(i) {
                k += 1;
            }
            if out[i].is_nan() {
                out[i] = self.y[known.get(k).copied().unwrap_or(first)];
            }
        }
        Some(out)
    }
}

/// What a line is, for how it is drawn.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Limit,
    Other,
    Main,
    Start,
    Split,
    Finish,
    Tick,
}

struct Line {
    kind: Kind,
    /// A way's name, repeated along it; a line's words; a kilometre's number.
    name: String,
    laid: Laid,
    /// The main way's point nearest its beginning: its height until one of its own is read.
    by: usize,
}

/// A course ready to be drawn.
pub struct Course {
    lines: Vec<Line>,
    cones: Laid,
}

impl Course {
    pub fn new(r: &Resolved, main: &Path) -> Course {
        let mut lines = Vec::new();
        let mut add = |kind: Kind, name: String, line: &[[f64; 2]]| {
            if line.len() > 1 {
                let laid = Laid::new(line);
                let by = 0;
                lines.push(Line {
                    kind,
                    name,
                    laid,
                    by,
                });
            }
        };
        for side in [-1.0, 1.0] {
            // (In a town no street is off the route, `Resolved::town_at`: no limit there.)
            for run in limit(main, side * crate::road_course::OFF_ROUTE, |p| r.town_at(p).is_some()) {
                add(Kind::Limit, String::new(), &run);
            }
        }
        for w in r.ins.iter().skip(1) {
            add(Kind::Other, w.name.clone(), &w.path.pts);
        }
        add(Kind::Main, String::new(), &main.pts);
        for k in 1..=(r.length() / 1000.0) as usize {
            if let Some((p, d)) = r.point_at(1000.0 * k as f64) {
                let across = [
                    [p[0] + TICK * d[1], p[1] - TICK * d[0]],
                    [p[0] - TICK * d[1], p[1] + TICK * d[0]],
                ];
                add(Kind::Tick, format!("{k}"), &across);
            }
        }
        for (p, l) in r.splits.iter().zip(&r.split_lines) {
            add(
                Kind::Split,
                format!("{}  km {:.2}", p.name, p.m / 1000.0),
                l,
            );
        }
        let km = format!("{}  km {:.2}", r.finish.name, r.finish.m / 1000.0);
        add(Kind::Finish, km, &r.finish_line);
        let ([x, z], yaw) = r.box_at;
        let (s, c) = yaw.sin_cos();
        let h = 0.5 * BOX_SIDE;
        // (A car's yaw: 0 along +x, turning towards −z.)
        let corner = |f: f64, d: f64| [x + f * c + d * s, z - f * s + d * c];
        let square = [
            corner(h, h),
            corner(h, -h),
            corner(-h, -h),
            corner(-h, h),
            corner(h, h),
        ];
        add(Kind::Start, String::new(), &square);
        add(Kind::Start, r.start.name.clone(), &r.start_line);
        let way = lines.iter().find(|l| l.kind == Kind::Main);
        let way = way.map_or(Vec::new(), |l| l.laid.pts.clone());
        for l in &mut lines {
            let Some(&p) = l.laid.pts.first() else {
                continue;
            };
            let far = |q: &[f64; 2]| (q[0] - p[0]).hypot(q[1] - p[1]);
            let all = way.iter().enumerate();
            let near = all.min_by(|a, b| far(a.1).total_cmp(&far(b.1)));
            l.by = near.map_or(0, |n| n.0);
        }
        Course {
            lines,
            cones: Laid::points(r.hints.clone()),
        }
    }

    /// The way and its kilometres alone: the rest is drawn by who makes the race (`editor`).
    pub fn way_alone(mut self) -> Course {
        self.lines.retain(|l| matches!(l.kind, Kind::Main | Kind::Tick));
        self.cones = Laid::points(Vec::new());
        self
    }

    /// Takes the heights of the ground that came into memory round `at` (x, z).
    pub fn read(&mut self, at: [f64; 2], h: impl Fn([f64; 2]) -> Option<f64>) {
        let mut budget = READS;
        self.cones.read(at, &mut budget, &h);
        for l in self.lines.iter_mut().rev() {
            l.laid.read(at, &mut budget, &h);
        }
    }

    /// The height of the main way's point nearest `p` that has one.
    pub fn height_by(&self, p: [f64; 2]) -> Option<f64> {
        let main = self.lines.iter().find(|l| l.kind == Kind::Main)?;
        let far = |q: &[f64; 2]| (q[0] - p[0]).hypot(q[1] - p[1]);
        let all = main.laid.pts.iter().zip(&main.laid.y);
        all.filter(|(_, y)| !y.is_nan())
            .min_by(|a, b| far(a.0).total_cmp(&far(b.0)))
            .map(|(_, y)| *y)
    }

    /// Paints it; `floor` is the height of what no ground was read for yet.
    pub fn paint(&self, painter: &egui::Painter, lens: &Lens, floor: f64) {
        let main = self.lines.iter().find(|l| l.kind == Kind::Main);
        let main: &[f64] = main.map_or(&[], |l| &l.laid.drawn);
        let mut words: Vec<(Pos2, String, Color32, f32)> = Vec::new();
        for l in &self.lines {
            // (A short line whose ground is not read lies at the main way's height by it.)
            let by = main.get(l.by).copied().unwrap_or(floor);
            let y = |i: usize| l.laid.drawn.get(i).copied().unwrap_or(by);
            let at = |i: usize| [l.laid.pts[i][0], y(i) + LIFT, l.laid.pts[i][1]];
            let (width, color) = match l.kind {
                Kind::Limit => (1.0, LIMIT),
                Kind::Other => (3.0, OTHER),
                Kind::Main => (5.0, WAY),
                Kind::Tick => (2.0, WAY),
                Kind::Split => (3.0, WHITE),
                Kind::Finish => (5.0, WHITE),
                Kind::Start => (4.0, GREEN),
            };
            let runs = runs(lens, (0..l.laid.pts.len()).map(at));
            // (The start's and the finish's lines stand out of the way they cross.)
            if matches!(l.kind, Kind::Start | Kind::Split | Kind::Finish) {
                for r in &runs {
                    painter.add(Shape::line(r.clone(), Stroke::new(width + 3.0, EDGE)));
                }
            }
            for r in runs {
                painter.add(Shape::line(r, Stroke::new(width, color)));
            }
            if l.name.is_empty() {
                continue;
            }
            // Its words: a way's along it, a line's off its right end on the screen, clear of the
            // line and of a cross-hair on it.
            let mut say = |i: usize, size: f32| {
                if let Some(p) = lens.point(at(i)).filter(|p| lens.rect.contains(*p)) {
                    let off = if size == LINE {
                        vec2(18.0, -20.0)
                    } else {
                        vec2(8.0, 0.0)
                    };
                    words.push((p + off, l.name.clone(), color, size));
                }
            };
            match l.kind {
                Kind::Other => (0..l.laid.pts.len())
                    .skip(6)
                    .step_by(18)
                    .for_each(|i| say(i, 14.0)),
                Kind::Tick => say(0, 13.0),
                _ => {
                    let x = |i: usize| lens.point(at(i)).map_or(f32::MIN, |p| p.x);
                    let last = l.laid.pts.len() - 1;
                    say(if x(last) > x(0) { last } else { 0 }, LINE);
                }
            }
        }
        for (i, p) in self.cones.pts.iter().enumerate() {
            let y = self.cones.drawn.get(i).copied().unwrap_or(floor);
            if let Some(c) = lens.point([p[0], y, p[1]]) {
                if lens.rect.expand(10.0).contains(c) {
                    cone(painter, c);
                }
            }
        }
        // (The start's and the finish's words first, the kilometres' last: one that would lie
        // over another is left out.)
        let mut taken: Vec<Rect> = Vec::new();
        words.sort_by(|a, b| b.3.total_cmp(&a.3));
        for (p, text, color, size) in words {
            let g = painter.layout_no_wrap(text, FontId::proportional(size), color);
            let r = Rect::from_min_size(p - vec2(0.0, 0.5 * g.size().y), g.size());
            let plate = r.expand2(vec2(5.0, 2.0));
            if taken.iter().any(|t| t.intersects(plate)) {
                continue;
            }
            taken.push(plate);
            painter.rect_filled(plate, 3.0, PLATE);
            painter.galley(r.min, g, color);
        }
    }
}

/// The line at `d` metres to one side of `main`, in the runs that lie that far from all of
/// it (inside a bend tighter than `d` there is none), without the points `none` holds for.
fn limit(main: &Path, d: f64, none: impl Fn([f64; 2]) -> bool) -> Vec<Vec<[f64; 2]>> {
    let laid = Laid::new(&main.pts);
    let mut out: Vec<Vec<[f64; 2]>> = vec![Vec::new()];
    for w in laid.pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
        let (nx, nz) = (-(b[1] - a[1]) / l, (b[0] - a[0]) / l);
        let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
        let p = [mid[0] + d * nx, mid[1] + d * nz];
        // (A metre: the chords' own bow.)
        if main.nearest(p).is_some_and(|(_, off)| off >= d.abs() - 1.0) && !none(p) {
            let run = out.last_mut().unwrap();
            // (From one side of a cut-out bend to the other no line is drawn.)
            let gap = run
                .last()
                .is_some_and(|q| (q[0] - p[0]).hypot(q[1] - p[1]) > 6.0 * STEP);
            if gap {
                out.push(vec![p]);
            } else {
                run.push(p);
            }
        } else if out.last().is_some_and(|r| !r.is_empty()) {
            out.push(Vec::new());
        }
    }
    out.retain(|r| r.len() > 1);
    out
}

/// A line's points on the screen, in the runs of it that are seen; points closer than a pixel
/// and a half to the last are left out.
fn runs(lens: &Lens, pts: impl Iterator<Item = [f64; 3]>) -> Vec<Vec<Pos2>> {
    let mut out: Vec<Vec<Pos2>> = Vec::new();
    let mut before: Option<DVec3> = None;
    let mut open = false;
    // (The end of the last piece, where it was left out for being near.)
    let mut skipped: Option<Pos2> = None;
    for p in pts {
        let c = lens.cam(p);
        let piece = before.and_then(|b| lens.line(b, c));
        // (A piece cut by the near plane ends its run, or begins one.)
        let whole_start = before.is_some_and(|b| b.z <= -NEAR);
        before = Some(c);
        let Some([a, b]) = piece else {
            if let (Some(s), Some(r)) = (skipped.take(), out.last_mut()) {
                r.push(s);
            }
            open = false;
            continue;
        };
        if !open || !whole_start {
            if let (Some(s), Some(r)) = (skipped.take(), out.last_mut()) {
                r.push(s);
            }
            out.push(vec![a]);
        }
        let run = out.last_mut().unwrap();
        if run.last().is_none_or(|q| q.distance(b) >= 1.5) {
            run.push(b);
            skipped = None;
        } else {
            skipped = Some(b);
        }
        open = c.z <= -NEAR;
    }
    if let (Some(s), Some(r)) = (skipped, out.last_mut()) {
        r.push(s);
    }
    out
}

/// A cone, its foot at `foot`.
pub fn cone(painter: &egui::Painter, foot: Pos2) {
    let pts = vec![
        foot + vec2(0.0, -13.0),
        foot + vec2(6.0, 1.0),
        foot + vec2(-6.0, 1.0),
    ];
    painter.add(Shape::convex_polygon(pts, CONE, Stroke::new(1.5, EDGE)));
}

/// A line over the points `pts`, with a dark edge.
pub fn stroke(painter: &egui::Painter, lens: &Lens, pts: &[[f64; 3]], width: f32, color: Color32) {
    let up = |p: &[f64; 3]| [p[0], p[1] + LIFT, p[2]];
    let runs = runs(lens, pts.iter().map(up));
    for (w, c) in [(width + 3.0, EDGE), (width, color)] {
        for r in &runs {
            painter.add(Shape::line(r.clone(), Stroke::new(w, c)));
        }
    }
}

/// The words of a line, off its right end on the screen.
pub fn words(painter: &egui::Painter, lens: &Lens, line: &[[f64; 3]], text: &str, color: Color32) {
    let ends = [line.first(), line.last()].into_iter().flatten();
    let seen = ends.filter_map(|p| lens.point(*p)).filter(|p| lens.rect.contains(*p));
    if let Some(p) = seen.max_by(|a, b| a.x.total_cmp(&b.x)) {
        plate(painter, p + vec2(14.0, -20.0), Align2::LEFT_CENTER, &[(text.into(), color)]);
    }
}

/// Words in a row on one dark plate, in more rows where `most` is not wide enough for one; where the
/// plate is, and each of the words on it.
pub fn row(painter: &egui::Painter, at: Pos2, anchor: Align2, most: f32, words: &[(String, Color32)]) -> (Rect, Vec<Rect>) {
    const GAP: f32 = 22.0;
    let mut rows: Vec<(f32, Vec<_>)> = vec![(0.0, Vec::new())];
    let mut h = 0.0f32;
    for (t, c) in words {
        let g = painter.layout_no_wrap(t.clone(), FontId::proportional(14.0), *c);
        let wide = g.size().x + GAP;
        h = h.max(g.size().y);
        if rows.last().is_some_and(|r| r.0 > 0.0 && r.0 + wide > most) {
            rows.push((0.0, Vec::new()));
        }
        let last = rows.last_mut().expect("one there is");
        last.0 += wide;
        last.1.push((g, *c));
    }
    let w = rows.iter().map(|r| r.0).fold(0.0, f32::max);
    let r = anchor.anchor_size(at, vec2(w, h * rows.len() as f32 + 14.0));
    painter.rect_filled(r, 6.0, PLATE);
    let mut each = Vec::new();
    for (i, (wide, all)) in rows.into_iter().enumerate() {
        let mut x = r.center().x - 0.5 * (wide - GAP);
        for (g, c) in all {
            let step = g.size().x + GAP;
            let at = pos2(x, r.min.y + 7.0 + h * i as f32);
            each.push(Rect::from_min_size(at, g.size()).expand2(vec2(0.5 * GAP, 0.0)));
            painter.galley(at, g, c);
            x += step;
        }
    }
    (r, each)
}

/// Lines of text on a dark plate whose corner `anchor` is at `at`.
pub fn plate(painter: &egui::Painter, at: Pos2, anchor: Align2, lines: &[(String, Color32)]) {
    let galleys: Vec<_> = lines
        .iter()
        .map(|(t, c)| {
            let g = painter.layout_no_wrap(t.clone(), FontId::proportional(14.0), *c);
            (g, *c)
        })
        .collect();
    let w = galleys.iter().map(|g| g.0.size().x).fold(0.0, f32::max);
    let h: f32 = galleys.iter().map(|g| g.0.size().y + 3.0).sum();
    let r = anchor.anchor_size(at, vec2(w + 20.0, h + 11.0));
    painter.rect_filled(r, 6.0, PLATE);
    let mut y = r.min.y + 7.0;
    for (g, c) in galleys {
        let tall = g.size().y;
        painter.galley(pos2(r.min.x + 10.0, y), g, c);
        y += tall + 3.0;
    }
}

/// The cross-hair at the view's middle.
pub fn cross(painter: &egui::Painter, c: Pos2) {
    for (width, color) in [(4.0, Color32::from_black_alpha(130)), (1.5, WHITE)] {
        for d in [vec2(1.0, 0.0), vec2(0.0, 1.0)] {
            for s in [-1.0, 1.0] {
                painter.line_segment(
                    [c + d * (5.0 * s), c + d * (14.0 * s)],
                    Stroke::new(width, color),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lens() -> Lens {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 900.0));
        // (Looking along −z, 90 degrees high.)
        let fov = std::f64::consts::FRAC_PI_2;
        Lens::new(DVec3::ZERO, DQuat::IDENTITY, fov, 16.0 / 9.0, rect)
    }

    /// A line from before the camera to behind it is cut at the near plane, on the line; one
    /// all behind it is gone.
    #[test]
    fn a_line_is_cut_at_the_near_plane() {
        let (a, b) = (DVec3::new(0.0, 0.0, -9.7), DVec3::new(10.0, 0.0, 9.7));
        let (p, q) = clip_near(a, b).unwrap();
        assert_eq!(p, a);
        assert!((q.z + NEAR).abs() < 1e-12, "{q}");
        let f = (q.z - a.z) / (b.z - a.z);
        assert!((q - (a + (b - a) * f)).length() < 1e-12);
        // The other way round: the same cut.
        let (r, s) = clip_near(b, a).unwrap();
        assert!((r - q).length() < 1e-9 && s == a);
        assert_eq!(clip_near(b, b * 2.0), None);
        assert_eq!(clip_near(a, a * 2.0), Some((a, a * 2.0)));
    }

    #[test]
    fn a_point_is_on_the_screen_where_it_is_seen() {
        let l = lens();
        assert_eq!(l.point([0.0, 0.0, -10.0]), Some(pos2(800.0, 450.0)));
        // 45 degrees up and to the right.
        assert_eq!(l.point([10.0, 10.0, -10.0]), Some(pos2(1250.0, 0.0)));
        assert_eq!(l.point([0.0, 0.0, 10.0]), None);
    }

    /// A line that passes behind the camera is two runs, each with both its ends.
    #[test]
    fn a_line_past_the_camera_is_two_runs() {
        let l = lens();
        let pts = [
            [-3.0, -1.0, -20.0],
            [-3.0, -1.0, -10.0],
            [-3.0, -1.0, 10.0],
            [3.0, -1.0, 10.0],
            [3.0, -1.0, -10.0],
            [3.0, -1.0, -20.0],
        ];
        let r = runs(&l, pts.into_iter());
        assert_eq!(r.len(), 2, "{r:?}");
        assert_eq!(r[0][0], l.point(pts[0]).unwrap());
        assert_eq!(*r[1].last().unwrap(), l.point(pts[5]).unwrap());
        assert!(r.iter().all(|r| r.len() == 3), "{r:?}");
    }

    /// Heights read as their ground comes: the rest has the nearest one's along the line.
    #[test]
    fn an_unread_height_is_the_nearest_ones() {
        let mut l = Laid::new(&[[0.0, 0.0], [80.0, 0.0]]);
        assert_eq!(l.pts.len(), 11);
        assert_eq!(l.heights(), None);
        let mut budget = 100;
        let ends = |p: [f64; 2]| match p[0] {
            x if x < 10.0 => Some(1.0),
            x if x > 70.0 => Some(5.0),
            _ => None,
        };
        l.read([0.0, 0.0], &mut budget, &ends);
        let want = [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 5.0, 5.0, 5.0, 5.0, 5.0];
        let ys = l.heights().unwrap();
        assert!(
            (0..=4).all(|i| ys[i] == want[i]) && (6..=10).all(|i| ys[i] == want[i]),
            "{ys:?}"
        );
        // What is drawn is what was read, kept from one frame to the next.
        assert_eq!(l.drawn, ys);
        // Kept, once read, and read no more than asked.
        budget = 2;
        l.read([0.0, 0.0], &mut budget, &|_| Some(9.0));
        assert_eq!((budget, l.unread, l.heights().unwrap()[0]), (0, 5, 1.0));
        assert_eq!(l.drawn, l.heights().unwrap());
        budget = 100;
        l.read([5000.0, 0.0], &mut budget, &|_| Some(9.0));
        assert_eq!(l.unread, 5);
    }

    /// The off-route limit of a straight line with a hairpin: nowhere nearer than its metres.
    #[test]
    fn the_limit_keeps_its_distance() {
        let main = Path::new(vec![[0.0, 0.0], [500.0, 0.0], [500.0, 40.0], [0.0, 40.0]]);
        for d in [-60.0, 60.0] {
            for r in limit(&main, d, |p| p[0] < 100.0) {
                assert!(r.iter().all(|p| p[0] >= 100.0));
                for p in r {
                    let off = main.nearest(p).unwrap().1;
                    assert!((59.0..=60.1).contains(&off), "{p:?}: {off}");
                }
            }
        }
    }
}
