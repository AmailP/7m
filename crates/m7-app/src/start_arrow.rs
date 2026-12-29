//! The way to the challenges: while no run is under way, a small gold arrow at the
//! screen's edge points to a challenge's start that is out of view (behind, to a side,
//! beyond the screen), with its name and its distance, only near it. A start in view
//! has none: its flag is seen. None while a run is under way. Each view (`views`) has the
//! arrows of its own car and camera, inside its rectangle. Drawn in egui on the run HUD's
//! background layer (the same font, panel and gold), so it shows on the touch layer and in
//! the browser as on the PC; it takes no input. On the players' minimaps every start is a
//! gold dot (`map_dots`).
//!
//! The starts are the world's `world::StartSpot`s (one a start marker drawn: the lot's
//! challenges, the coast road's run on its scene).

use crate::challenges::Place;
use crate::run_hud::{lay, GOLD, PANEL, SMALL, TEXT};
use crate::views::{hud_camera, Follows, HudCams, PerView, Picture, PictureOf, ViewId};
use crate::world::StartSpot;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use egui::{pos2, vec2, Pos2, Rect, Vec2 as EVec2};

pub struct StartArrowPlugin;

impl Plugin for StartArrowPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            EguiPrimaryContextPass,
            start_arrow_ui.after(crate::run_hud::run_hud_ui),
        )
        .add_systems(Update, map_dots.in_set(crate::Stage::Hud));
    }
}

/// The most starts pointed to at once, the nearest first. Design choice: two, so on the
/// lot both its challenges are found from anywhere on it, without a fan of arrows where
/// more starts lie about.
pub const MAX_SHOWN: usize = 2;
/// A start farther than this from the car gets no arrow [m]: they show only in
/// the start's vicinity. Basis: the owner's figure, half the lot's width
/// (`layout::LOT_HALF_X`), so on the lot only the box you are by is pointed to, and on
/// the coast road it shows only in the last stretch before the box; a design choice.
pub const FAR_M: f64 = 100.0;
/// ... and it fades in over this much nearer [m], so it does not pop in at the edge of
/// the range (a design choice: a fifth of the range, about a second and a half at town
/// speed).
pub const FAR_BAND_M: f64 = 20.0;
/// Within this of a start's middle the car is at it [m]: nothing points there, in view
/// or not. Basis: the 6 m start box's corner is 4.2 m out, and a car beside it a few
/// metres more.
pub const HERE_M: f64 = 15.0;
/// How quickly an arrow comes and goes [s from nothing to full] (a design choice: as
/// the start markers' own 0.4 s, a little quicker).
const FADE_S: f32 = 0.3;
/// The arrows' band inside the 3D view [pt and parts of its height]: its sides this far
/// in (as the run HUD's lap list), its top under the minimap (a quarter of the height
/// under the top line) and its bottom over the dials' panel (both shares of the view's
/// height, set by eye on the 1600x900 pictures and the iPad's layout).
const EDGE: f32 = 36.0;
const FRAME_TOP: f32 = 0.36;
const FRAME_BOTTOM: f32 = 0.7;
/// The arrow's length and its width at the back [pt] (a design choice: as big as the
/// HUD's 16 pt text, so it is seen in the corner of the eye).
const ARROW_LEN: f32 = 18.0;
const ARROW_W: f32 = 16.0;
/// The gap kept between the band and a touch control beside it [pt] (a design choice:
/// as the run HUD's gap between its parts).
const GAP: f32 = 6.0;
/// The narrowest band the arrows are drawn in [pt]: the longest words (about 26
/// characters of the 13 pt font, some 210 pt with the panel's padding) and an arrow
/// either side. Narrower (a minimised or tiny window), nothing is drawn.
const MIN_FRAME_W: f32 = 250.0;

/// A start's dot on a minimap and the dark rim round it, in parts of the map's side [%],
/// and their colours (sRGB; as the car's arrow there, `hud`).
const DOT: f32 = 4.0;
const DOT_RIM: f32 = 0.8;
const DOT_GOLD: Color = Color::srgb(0.788, 0.686, 0.294);
const DOT_DARK: Color = Color::srgb(0.055, 0.067, 0.106);

/// The dot of the start `spot` on the minimap `map`: a clear node as large as the map, the
/// dot in its middle.
#[derive(Component)]
struct MapDot {
    map: Entity,
    spot: Entity,
}

/// Give every new start its dot on each minimap, take away those of starts gone, and lay
/// each where the map's picture shows its start.
fn map_dots(
    mut commands: Commands,
    spots: Query<&StartSpot>,
    new: Query<Entity, Added<StartSpot>>,
    nodes: Query<(Entity, &PictureOf)>,
    maps: Query<&Picture, With<crate::minimap::MinimapMode>>,
    mut dots: Query<(Entity, &MapDot, &mut UiTransform)>,
) {
    let lie = |map: Entity, spot: &StartSpot| {
        let at = maps.get(map).ok()?.shown()?.place(spot.at)?;
        let off = 100.0 * (at - 0.5);
        Some(UiTransform::from_translation(Val2::percent(off.x, off.y)))
    };
    for (spot, (node, map)) in new.iter().flat_map(|s| nodes.iter().map(move |n| (s, n))) {
        if !maps.contains(map.0) {
            continue;
        }
        let side = DOT + 2.0 * DOT_RIM;
        commands.entity(node).with_child((
            MapDot { map: map.0, spot },
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            // (off the map until it has a picture)
            spots
                .get(spot)
                .ok()
                .and_then(|s| lie(map.0, s))
                .unwrap_or(UiTransform::from_translation(Val2::percent(200, 0))),
            children![(
                Node {
                    width: percent(side),
                    height: percent(side),
                    border: UiRect::all(percent(DOT_RIM)),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(DOT_GOLD),
                BorderColor::all(DOT_DARK),
            )],
        ));
    }
    for (e, dot, mut t) in &mut dots {
        match spots.get(dot.spot) {
            Ok(spot) => {
                if let Some(at) = lie(dot.map, spot) {
                    t.set_if_neq(at);
                }
            }
            Err(_) => commands.entity(e).despawn(),
        }
    }
}

/// A start to point to: its place and its distance from the car [m].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub place: Place,
    pub dist: f64,
}

/// The starts to point to from the car at `car` (world x, z), nearest first: at most
/// `MAX_SHOWN`, none farther than `FAR_M`, none the car is at (`HERE_M`), none while a
/// run is under way (`running`).
pub fn targets(spots: &[StartSpot], car: [f64; 2], running: bool) -> Vec<Target> {
    if running {
        return Vec::new();
    }
    let mut v: Vec<Target> = spots
        .iter()
        .map(|s| Target {
            place: s.place,
            dist: (s.at[0] - car[0]).hypot(s.at[2] - car[1]),
        })
        .filter(|t| t.dist > HERE_M && t.dist <= FAR_M)
        .collect();
    v.sort_by(|a, b| a.dist.total_cmp(&b.dist));
    v.truncate(MAX_SHOWN);
    v
}

/// How strongly a start `dist` metres off is pointed to (0..1): nothing while it is in
/// view (its flag is seen); out of view fading in from nothing at `FAR_M` to full at
/// `FAR_M - FAR_BAND_M`.
pub fn strength(dist: f64, in_view: bool) -> f32 {
    if in_view {
        return 0.0;
    }
    ((FAR_M - dist) / FAR_BAND_M).clamp(0.0, 1.0) as f32
}

/// The words beside the arrow: the place's name and the distance, in tens of metres
/// under a kilometre, in tenths of a kilometre from there ("SCRUB LOOP 340 m",
/// "LAMPARE - CEFALÙ 1.2 km").
pub fn words(place: Place, dist: f64) -> String {
    let d = if dist < 995.0 {
        format!("{} m", ((dist / 10.0).round() * 10.0) as i64)
    } else {
        format!("{:.1} km", dist / 1000.0)
    };
    format!("{} {d}", place.label())
}

/// Where on `frame`'s edge a ray from its centre going `dir` (screen points, y down)
/// meets it.
pub fn on_edge(frame: Rect, dir: EVec2) -> Pos2 {
    let c = frame.center();
    let half = frame.size() / 2.0;
    let d = if dir.length_sq() < 1e-12 {
        vec2(0.0, 1.0)
    } else {
        dir.normalized()
    };
    // (The nearer of the side and the top or bottom the ray reaches.)
    let tx = if d.x.abs() > 1e-6 {
        half.x / d.x.abs()
    } else {
        f32::INFINITY
    };
    let ty = if d.y.abs() > 1e-6 {
        half.y / d.y.abs()
    } else {
        f32::INFINITY
    };
    c + d * tx.min(ty)
}

/// Where a start shows on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seen {
    /// In view, at this point (screen points): no arrow.
    In(Pos2),
    /// Ahead but out of view (off the screen, or down behind the dials' panel), this way
    /// from the view's middle (y down).
    Out(EVec2),
    /// Behind the camera, on this side (1 right, -1 left).
    Behind(f32),
}

/// `v` kept between `lo` and `hi`, never panicking: `lo` wins where the two cross (a
/// screen too small for what is kept in it).
fn fit(v: f32, lo: f32, hi: f32) -> f32 {
    v.min(hi).max(lo)
}

/// The rectangles the arrows are laid out in, on a screen whose 3D view covers `view`
/// (points; the egui screen, less the telemetry panel when it is open), clear of `avoid`
/// (the touch layer's buttons and pedals):
/// - `frame`, the band the edge arrows run round: `EDGE` in from the view's sides,
///   from `FRAME_TOP` to `FRAME_BOTTOM` of its height, narrowed past any of `avoid`
///   reaching into that band;
/// - `sight`, where a start counts as in view: the view down to `FRAME_BOTTOM` (under it
///   are the dials, the pedals' bars and the bottom-right panel: a start seen only
///   there gets its arrow).
///
/// `None` on a view too small for an arrow and its words (a minimised window).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frames {
    pub frame: Rect,
    pub sight: Rect,
}

pub fn frames(view: Rect, avoid: &[Rect]) -> Option<Frames> {
    let h = view.height();
    let mut frame = Rect::from_min_max(
        pos2(view.left() + EDGE, view.top() + FRAME_TOP * h),
        pos2(view.right() - EDGE, view.top() + FRAME_BOTTOM * h),
    );
    for a in avoid {
        if a.bottom() < frame.top() || a.top() > frame.bottom() {
            continue;
        }
        if a.center().x > view.center().x {
            frame.max.x = frame.max.x.min(a.left() - GAP);
        } else {
            frame.min.x = frame.min.x.max(a.right() + GAP);
        }
    }
    let sight = Rect::from_min_max(
        pos2(view.left() + 4.0, view.top() + 4.0),
        pos2(view.right() - 4.0, view.top() + FRAME_BOTTOM * h),
    );
    // (Room for the widest words seen beside an arrow, about 26 characters at 13 pt, and
    // an arrow's length above and below.)
    let ok = frame.width() >= MIN_FRAME_W && frame.height() >= 2.0 * ARROW_LEN;
    ok.then_some(Frames { frame, sight })
}

/// A start seen by the camera: `local` its place in the camera's frame (x right, y up,
/// looking down -z), `ndc` its place on the camera's picture (-1..1 across and up),
/// `view` the 3D view on the screen and `sight` the part of it that counts as in view.
pub fn classify(local: Vec3, ndc: Option<Vec2>, view: Rect, sight: Rect) -> Option<Seen> {
    if local.z >= 0.0 {
        return Some(Seen::Behind(if local.x >= 0.0 { 1.0 } else { -1.0 }));
    }
    let n = ndc?;
    let p = pos2(
        view.left() + (n.x + 1.0) / 2.0 * view.width(),
        view.top() + (1.0 - n.y) / 2.0 * view.height(),
    );
    Some(if sight.contains(p) {
        Seen::In(p)
    } else {
        Seen::Out(p - view.center())
    })
}

/// Where the arrow for a start seen as `seen` goes: its tip and the way it points
/// (unit, y down). Ahead out of view: on `frame`'s edge, pointing out towards it;
/// behind: at `frame`'s bottom corner on its side, pointing out and down (never over the
/// car, which the chase view keeps in the middle). In view: none.
pub fn arrow_at(frame: Rect, seen: Seen) -> Option<(Pos2, EVec2)> {
    Some(match seen {
        Seen::In(_) => return None,
        Seen::Out(dir) => (
            on_edge(frame, dir),
            if dir.length_sq() < 1e-12 {
                vec2(0.0, 1.0)
            } else {
                dir.normalized()
            },
        ),
        Seen::Behind(side) => {
            let x = if side > 0.0 {
                frame.right()
            } else {
                frame.left()
            };
            (pos2(x, frame.bottom()), vec2(side, 1.0).normalized())
        }
    })
}

/// An arrow as laid out: its tip, the way it points and its words' panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Laid {
    pub tip: Pos2,
    pub dir: EVec2,
    pub words: Rect,
}

/// Lays out the arrows for starts seen as `items` (each with its words' panel's size),
/// nearest first, in the band `f.frame` (already clear of the touch controls): each
/// where `arrow_at` puts it, its words beside it on its inner side, moved up past one
/// already laid out that it would cover. `None` for one in view, or that does not fit
/// (its words wider or taller than the band).
pub fn lay_out(f: Frames, items: &[(Seen, EVec2)]) -> Vec<Option<Laid>> {
    let mut taken: Vec<Rect> = Vec::new();
    items
        .iter()
        .map(|&(on, size)| {
            if f.frame.width() < size.x || f.frame.height() < size.y {
                return None;
            }
            let (mut tip, d) = arrow_at(f.frame, on)?;
            let words = |tip: Pos2| -> Rect {
                let back = tip - d * (ARROW_LEN + 6.0);
                let min = pos2(
                    fit(
                        back.x - size.x / 2.0 - d.x * size.x / 2.0,
                        f.frame.left(),
                        f.frame.right() - size.x,
                    ),
                    fit(
                        back.y - size.y / 2.0 - d.y * size.y / 2.0,
                        f.frame.top(),
                        f.frame.bottom() - size.y,
                    ),
                );
                Rect::from_min_size(min, size)
            };
            let whole = |tip: Pos2| {
                words(tip).union(Rect::from_center_size(tip, EVec2::splat(ARROW_LEN * 2.0)))
            };
            for _ in 0..MAX_SHOWN {
                if !taken.iter().any(|t| t.intersects(whole(tip))) {
                    break;
                }
                tip.y -= size.y + 6.0;
            }
            taken.push(whole(tip));
            Some(Laid {
                tip,
                dir: d,
                words: words(tip),
            })
        })
        .collect()
}

/// The touch layer's controls in `l` (laid out on the 3D view, its top left at `origin`)
/// as screen rectangles: pedals, shift buttons, handbrake, corner buttons and ROOF.
pub fn touch_controls(l: &crate::touch::TouchLayout, origin: Pos2) -> Vec<Rect> {
    [l.throttle, l.brake, l.shift_up, l.shift_down, l.handbrake]
        .into_iter()
        .chain(l.buttons.iter().map(|b| b.1))
        .chain(l.roof)
        .map(|r| {
            Rect::from_min_max(pos2(r.min.x, r.min.y), pos2(r.max.x, r.max.y))
                .translate(origin.to_vec2())
        })
        .filter(|r| r.is_positive())
        .collect()
}

/// How strongly an arrow shows after `dt` seconds going from `shown` towards `want`
/// (both 0..1): at most `dt / FADE_S` of the way.
pub fn ease(shown: f32, want: f32, dt: f32) -> f32 {
    shown + (want - shown).clamp(-dt / FADE_S, dt / FADE_S)
}

/// The starts pointed to in one view: per place (`Place::index`) how strongly it
/// shows, eased, and where it was last seen and how far (kept, so one that drops out of
/// the list fades where it was).
type Shown = Vec<(f32, Option<(Seen, f64)>)>;

/// Draws every view's arrows for this frame, in its own rectangle, for the car it follows.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn start_arrow_ui(
    mut contexts: EguiContexts,
    runs: Res<crate::course_run::Runs>,
    sim: Res<crate::SimRes>,
    rewind: Res<crate::telemetry::Rewind>,
    time: Res<Time<Real>>,
    spots: Query<&StartSpot>,
    cams: Query<(&ViewId, &Follows, &Camera, &GlobalTransform), With<crate::camera::MainCamera>>,
    huds: HudCams,
    touch: Option<Res<crate::touch_view::TouchMode>>,
    mut shown: Local<PerView<Shown>>,
    course_map: Option<Res<crate::course_map::CourseMap>>,
) -> Result {
    use crate::courses::Phase;
    // (The map has the view to itself.)
    if course_map.is_some_and(|m| m.open) {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?.clone();
    let screen = ctx.content_rect();
    let spots: Vec<StartSpot> = spots.iter().copied().collect();
    let running = runs
        .run
        .as_ref()
        .is_some_and(|r| matches!(r.1.phase, Phase::Armed | Phase::Running));
    for (id, follows, cam, at) in &cams {
        // The view on the screen: its HUD camera's viewport (it ends above the telemetry
        // panel), in Bevy's logical pixels, which are egui's points unless egui is scaled.
        let view = hud_camera(&huds, *id)
            .and_then(|c| c.logical_viewport_rect())
            .map_or(screen, |r| {
                Rect::from_min_max(pos2(r.min.x, r.min.y), pos2(r.max.x, r.max.y))
            })
            .intersect(screen);
        // (On the touch layer, the first view's, its buttons and pedals are kept clear: the
        // live layout, laid on the HUD camera's viewport, ROOF button included.)
        let avoid: Vec<Rect> = touch
            .as_ref()
            .filter(|t| t.enabled && t.visible && *id == ViewId::FIRST)
            .map_or(Vec::new(), |t| touch_controls(&t.layout, view.min));
        let Some(f) = frames(view, &avoid) else {
            continue;
        };
        let pose = sim.0.cars[follows.car].car.chassis_pose();
        let car = [pose.translation.x, pose.translation.z];
        // (Over a replay nothing: the car shown is a recorded one.)
        let list = if rewind.shown_of(follows.car).is_some() {
            Vec::new()
        } else {
            targets(&spots, car, running)
        };
        draw(
            &ctx,
            *id,
            (cam, at),
            view,
            f,
            &spots,
            &list,
            shown.of(*id),
            time.delta_secs(),
        );
    }
    Ok(())
}

/// One view's arrows: `list` the starts to point to, `cam` its 3D camera, `view` its place
/// on the screen with the bands `f`, `shown` what it showed last.
#[allow(clippy::too_many_arguments)]
fn draw(
    ctx: &egui::Context,
    id: ViewId,
    cam: (&Camera, &GlobalTransform),
    view: Rect,
    f: Frames,
    spots: &[StartSpot],
    list: &[Target],
    shown: &mut Shown,
    dt: f32,
) {
    let places = Place::all();
    shown.resize(places.len(), (0.0, None));
    // What each place wants now, and where.
    let mut want = vec![0.0f32; places.len()];
    for t in list {
        let Some(s) = spots.iter().find(|s| s.place == t.place) else {
            continue;
        };
        let at = crate::origin::to_render(s.aim[0], s.aim[1], s.aim[2]);
        let (c, g) = cam;
        let local = g.affine().inverse().transform_point3(at);
        let ndc = c.world_to_ndc(g, at).map(|n| n.truncate());
        let Some(on) = classify(local, ndc, view, f.sight) else {
            continue;
        };
        let in_view = matches!(on, Seen::In(_));
        want[t.place.index()] = strength(t.dist, in_view);
        // (One coming into view fades where its arrow was.)
        if !in_view {
            shown[t.place.index()].1 = Some((on, t.dist));
        }
    }
    for (s, w) in shown.iter_mut().zip(&want) {
        s.0 = ease(s.0, *w, dt);
    }
    // Nearest first, so the nearest keeps its place.
    let mut order: Vec<Place> = places
        .into_iter()
        .filter(|p| shown[p.index()].0 > 0.01 && shown[p.index()].1.is_some())
        .collect();
    order.sort_by(|a, b| {
        let d = |p: &Place| shown[p.index()].1.map_or(f64::INFINITY, |s| s.1);
        d(a).total_cmp(&d(b))
    });
    let pad = vec2(7.0, 4.0);
    let texts: Vec<_> = order
        .iter()
        .map(|p| {
            let (a, last) = shown[p.index()];
            let dist = last.map_or(0.0, |l| l.1);
            lay(ctx, &words(*p, dist), SMALL, TEXT.gamma_multiply(a))
        })
        .collect();
    let items: Vec<(Seen, EVec2)> = order
        .iter()
        .zip(&texts)
        .filter_map(|(p, g)| Some((shown[p.index()].1?.0, g.size() + 2.0 * pad)))
        .collect();
    let laid = lay_out(f, &items);
    let layer = egui::LayerId::new(
        egui::Order::Background,
        // (The first view's name as it was before there were several: egui draws layers of
        // one order in their ids' order.)
        match id {
            ViewId::FIRST => egui::Id::new("start_arrow"),
            _ => egui::Id::new(("start_arrow", id.0)),
        },
    );
    // (Clipped to the view: nothing of it over another's.)
    let painter = ctx.layer_painter(layer).with_clip_rect(view);
    for ((p, g), l) in order.iter().zip(texts).zip(laid) {
        let Some(l) = l else {
            continue;
        };
        let a = shown[p.index()].0;
        let side = vec2(-l.dir.y, l.dir.x) * (ARROW_W / 2.0);
        let base = l.tip - l.dir * ARROW_LEN;
        painter.add(egui::Shape::convex_polygon(
            vec![l.tip, base + side, base - side],
            GOLD.gamma_multiply(a),
            egui::Stroke::new(2.0, PANEL.gamma_multiply(a)),
        ));
        painter.rect_filled(l.words, 6.0, PANEL.gamma_multiply(a));
        painter.galley(l.words.min + pad, g, TEXT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot(place: Place, x: f64, z: f64) -> StartSpot {
        StartSpot {
            place,
            at: [x, 0.0, z],
            aim: [x, 8.0, z],
        }
    }

    /// The nearest two starts, nearest first; none the car is at, none past `FAR_M`, none
    /// during a run.
    #[test]
    fn it_points_to_the_nearest_starts_within_reach() {
        let spots = [
            spot(Place::Circuit, 70.0, 0.0),
            spot(Place::Yard, 0.0, 60.0),
            spot(Place::race("coast", "A RACE"), 130.0, 0.0),
        ];
        let t = targets(&spots, [0.0, 0.0], false);
        assert_eq!(
            t.iter().map(|t| t.place).collect::<Vec<_>>(),
            [Place::Yard, Place::Circuit]
        );
        assert!((t[0].dist - 60.0).abs() < 1e-9);
        assert!(targets(&spots, [0.0, 0.0], true).is_empty(), "during a run");
        // At the yard's box: only the loop is pointed to; the coast road too far.
        let t = targets(&spots, [0.0, 55.0], false);
        assert_eq!(
            t.iter().map(|t| t.place).collect::<Vec<_>>(),
            [Place::Circuit]
        );
        // Within `FAR_M` of the coast start it is pointed to, not beyond.
        let t = targets(&spots[2..], [40.0, 0.0], false);
        assert_eq!(t.len(), 1);
        assert!(targets(&spots[2..], [20.0, 0.0], false).is_empty());
    }

    /// Out of view in full near the start, fading in over the last band of the range;
    /// in view nothing, near or far.
    #[test]
    fn it_shows_only_out_of_view_and_near() {
        assert_eq!(strength(30.0, false), 1.0);
        assert_eq!(strength(70.0, false), 1.0);
        assert_eq!(strength(FAR_M - FAR_BAND_M, false), 1.0);
        assert!((strength(FAR_M - FAR_BAND_M / 2.0, false) - 0.5).abs() < 1e-6);
        assert_eq!(strength(FAR_M, false), 0.0);
        assert_eq!(strength(150.0, false), 0.0);
        for d in [16.0, 30.0, 70.0, 90.0, 150.0] {
            assert_eq!(strength(d, true), 0.0, "{d} m in view");
        }
    }

    #[test]
    fn its_words_give_the_name_and_the_distance() {
        assert_eq!(words(Place::Circuit, 337.0), "SCRUB LOOP 340 m");
        assert_eq!(words(Place::Yard, 994.0), "TEST YARD 990 m");
        assert_eq!(words(Place::Yard, 996.0), "TEST YARD 1.0 km");
        assert_eq!(words(Place::race("a-race", "A - B"), 1240.0), "A - B 1.2 km");
    }

    /// The arrow sits where the way to the start leaves the frame.
    #[test]
    fn the_arrow_sits_on_the_frame_s_edge() {
        let f = Rect::from_min_max(pos2(0.0, 0.0), pos2(200.0, 100.0));
        assert_eq!(on_edge(f, vec2(1.0, 0.0)), pos2(200.0, 50.0));
        assert_eq!(on_edge(f, vec2(0.0, 1.0)), pos2(100.0, 100.0));
        assert_eq!(on_edge(f, vec2(-1.0, -1.0)), pos2(50.0, 0.0));
        // (No way at all: straight down.)
        assert_eq!(on_edge(f, vec2(0.0, 0.0)), pos2(100.0, 100.0));
        // Behind: the bottom corner on its side, pointing out and down.
        let (tip, d) = arrow_at(f, Seen::Behind(-1.0)).unwrap();
        assert_eq!(tip, pos2(0.0, 100.0));
        assert!(d.x < 0.0 && d.y > 0.0);
        // In view: none.
        assert_eq!(arrow_at(f, Seen::In(pos2(50.0, 50.0))), None);
        let v = screen(1600.0, 900.0);
        let fr = frames(v, &[]).unwrap();
        let laid = lay_out(fr, &[(Seen::In(pos2(800.0, 400.0)), vec2(160.0, 22.0))]);
        assert_eq!(laid, [None]);
    }

    fn screen(w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h))
    }

    /// Every kind of arrow, a wide label each.
    fn all_kinds() -> Vec<(Seen, EVec2)> {
        let size = vec2(210.0, 22.0);
        vec![
            (Seen::In(pos2(5.0, 5.0)), size),
            (Seen::In(pos2(-50.0, 9000.0)), size),
            (Seen::Out(vec2(1.0, -0.2)), size),
            (Seen::Out(vec2(0.0, 0.0)), size),
            (Seen::Behind(1.0), size),
            (Seen::Behind(-1.0), size),
        ]
    }

    /// A tiny window, a narrow or a short one, or one minimised to nothing: no panic,
    /// and nothing drawn where the words do not fit.
    #[test]
    fn a_small_or_empty_window_draws_nothing_and_does_not_panic() {
        assert_eq!(frames(screen(0.0, 0.0), &[]), None);
        assert_eq!(frames(screen(1.0, 1.0), &[]), None);
        assert_eq!(frames(screen(200.0, 900.0), &[]), None, "narrow");
        assert_eq!(frames(screen(1600.0, 80.0), &[]), None, "short");
        for w in [0.0, 1.0, 37.0, 120.0, 250.0, 330.0, 800.0, 1600.0] {
            for h in [0.0, 1.0, 30.0, 110.0, 200.0, 900.0] {
                let v = screen(w, h);
                if let Some(f) = frames(v, &[]) {
                    for l in lay_out(f, &all_kinds()).into_iter().flatten() {
                        assert!(l.tip.x.is_finite() && l.words.min.y.is_finite());
                    }
                }
                // (And bands too small, given by hand: laid out as nothing, no panic.)
                let f = Frames {
                    frame: Rect::from_min_size(pos2(10.0, 10.0), vec2(w / 8.0, h / 8.0)),
                    sight: Rect::from_min_size(pos2(4.0, 4.0), vec2(w / 8.0, h / 8.0)),
                };
                let laid = lay_out(f, &all_kinds());
                if w <= 250.0 {
                    assert!(laid.iter().all(|l| l.is_none()), "{w}x{h}: {laid:?}");
                }
            }
        }
    }

    /// Two arrows the same way: the second moves up clear of the first.
    #[test]
    fn a_second_arrow_moves_clear_of_the_first() {
        let v = screen(1600.0, 900.0);
        let f = frames(v, &[]).unwrap();
        let size = vec2(160.0, 22.0);
        for on in [Seen::Behind(1.0), Seen::Out(vec2(1.0, 0.1))] {
            let laid = lay_out(f, &[(on, size), (on, size)]);
            let (a, b) = (laid[0].unwrap(), laid[1].unwrap());
            assert!(!a.words.intersects(b.words), "{on:?}: {a:?} {b:?}");
            assert!(b.tip.y < a.tip.y, "{on:?}: the second above");
        }
        // An arrow's words stay in the band.
        let a = lay_out(f, &[(Seen::Out(vec2(1.0, 0.0)), size)])[0].unwrap();
        assert!(f.frame.expand(1.0).contains_rect(a.words), "{a:?}");
    }

    /// In view only above the dials: lower down it counts as out of view; behind the
    /// camera on its side.
    #[test]
    fn in_view_is_the_view_above_the_dials() {
        let v = screen(1600.0, 900.0);
        let f = frames(v, &[]).unwrap();
        let ahead = Vec3::new(0.0, 0.0, -10.0);
        assert_eq!(
            classify(ahead, Some(Vec2::new(0.0, 0.0)), v, f.sight),
            Some(Seen::In(pos2(800.0, 450.0)))
        );
        // (Low on the picture, where the dials are.)
        let low = classify(ahead, Some(Vec2::new(0.0, -0.8)), v, f.sight);
        assert!(matches!(low, Some(Seen::Out(d)) if d.y > 0.0), "{low:?}");
        // (Off to the right.)
        let right = classify(ahead, Some(Vec2::new(1.4, 0.0)), v, f.sight);
        assert!(
            matches!(right, Some(Seen::Out(d)) if d.x > 0.0),
            "{right:?}"
        );
        assert_eq!(
            classify(Vec3::new(-3.0, 0.0, 5.0), None, v, f.sight),
            Some(Seen::Behind(-1.0))
        );
    }

    /// The touch layer's controls in the band narrow it from their side.
    #[test]
    fn the_band_keeps_clear_of_the_touch_controls() {
        let v = screen(1180.0, 820.0);
        let pedals = Rect::from_min_max(pos2(1000.0, 380.0), pos2(1150.0, 800.0));
        let corner = Rect::from_min_max(pos2(20.0, 20.0), pos2(80.0, 80.0));
        let f = frames(v, &[pedals, corner]).unwrap();
        assert!(f.frame.right() <= pedals.left() - GAP);
        assert_eq!(f.frame.left(), EDGE, "the corner button is above the band");
    }

    /// The fade goes a share of the way a frame, and no further than it is asked.
    #[test]
    fn the_fade_eases_in_and_out() {
        assert!((ease(0.0, 1.0, 0.1) - 0.1 / FADE_S).abs() < 1e-6);
        assert_eq!(ease(0.9, 1.0, 1.0), 1.0);
        assert_eq!(ease(0.05, 0.0, 1.0), 0.0);
        assert_eq!(ease(0.5, 0.5, 0.016), 0.5);
    }

    /// The controls avoided are the live layout's, ROOF included (a car with a control of
    /// its own), moved onto the view; the band keeps clear of the ROOF button too.
    #[test]
    fn the_touch_controls_include_the_roof_button() {
        use crate::touch::{layout, Insets};
        let size = Vec2::new(1180.0, 820.0);
        let plain = touch_controls(&layout(size, Insets::default(), false), pos2(0.0, 0.0));
        let l = layout(size, Insets::default(), true);
        let roof = l.roof.expect("a ROOF button");
        let with = touch_controls(&l, pos2(0.0, 0.0));
        assert_eq!(with.len(), plain.len() + 1);
        let r = Rect::from_min_max(pos2(roof.min.x, roof.min.y), pos2(roof.max.x, roof.max.y));
        assert!(with.contains(&r));
        let moved = touch_controls(&l, pos2(0.0, 30.0));
        assert!(moved.contains(&r.translate(vec2(0.0, 30.0))));
        let v = screen(size.x, size.y);
        let f = frames(v, &with).unwrap();
        for a in &with {
            let in_band = a.bottom() >= f.frame.top() && a.top() <= f.frame.bottom();
            assert!(
                !in_band || !f.frame.intersects(*a),
                "{a:?} in {:?}",
                f.frame
            );
        }
    }

    /// Two players' maps: each start has a dot on both, where that map shows it; the dots
    /// stay while the map keeps its picture and go with their start.
    #[test]
    fn a_start_s_dots_keep_to_the_maps_as_drawn() {
        use bevy::ecs::system::RunSystemOnce;
        let mut w = World::new();
        w.init_resource::<Assets<Image>>();
        w.insert_resource(Time::<()>::default());
        w.run_system_once(|mut c: Commands, mut images: ResMut<Assets<Image>>| {
            for k in 0..2 {
                let profile = crate::views::Profile {
                    light: crate::views::Light::Flat,
                    place: crate::views::Place::Picture { rate: Some(20.0) },
                };
                let of = (ViewId(k), Follows::default());
                crate::views::spawn_view(&mut c, &mut images, of, profile)
                    .1
                    .insert(crate::minimap::MinimapMode::default());
            }
        })
        .unwrap();
        // (From above, x up and z right, player 2's map three times as wide.)
        let look = |w: &mut World, x: f32| {
            for (v, mut p) in w.query::<(&ViewId, &mut Picture)>().iter_mut(w) {
                let at = Transform::from_xyz(x, 9.0, 0.0);
                let mut lens = OrthographicProjection::default_3d();
                lens.scaling_mode = bevy::camera::ScalingMode::FixedVertical {
                    viewport_height: [400.0, 1200.0][v.0],
                };
                let at = at.looking_at(Vec3::new(x, 0.0, 0.0), Vec3::X);
                p.show = Some((at, Projection::Orthographic(lens)));
            }
            w.run_system_once(crate::views::draw_pictures).unwrap();
        };
        let maps: Vec<(usize, Entity)> = w
            .query_filtered::<(&ViewId, Entity), With<Picture>>()
            .iter(&w)
            .map(|(v, e)| (v.0, e))
            .collect();
        for (_, e) in &maps {
            w.spawn(PictureOf(*e));
        }
        let start = w.spawn(spot(Place::Yard, 100.0, 40.0)).id();
        let dots: bevy::ecs::system::SystemId = w.register_system(map_dots);
        let at = |w: &mut World| {
            w.run_system(dots).unwrap();
            let mut q = w.query::<(&MapDot, &UiTransform)>();
            let mut v: Vec<(usize, [i32; 2])> = q
                .iter(w)
                .map(|(d, t)| {
                    let (Val::Percent(x), Val::Percent(y)) = (t.translation.x, t.translation.y)
                    else {
                        panic!("{t:?}")
                    };
                    let k = maps.iter().find(|m| m.1 == d.map).unwrap().0;
                    (k, [x, y].map(|v| (300.0 * v).round() as i32))
                })
                .collect();
            v.sort();
            v
        };
        // (The first run gives them their dots, there at once.)
        look(&mut w, 0.0);
        w.run_system(dots).unwrap();
        // 100 m ahead and 40 m to the right: a quarter and a tenth of 400 m.
        let first = [(0, [3000, -7500]), (1, [1000, -2500])];
        assert_eq!(at(&mut w), first);
        look(&mut w, 60.0);
        assert_eq!(at(&mut w), first, "the picture stays, and so do its dots");
        w.resource_mut::<Time>()
            .advance_by(std::time::Duration::from_millis(50));
        look(&mut w, 60.0);
        assert_eq!(at(&mut w), [(0, [3000, -3000]), (1, [1000, -1000])]);
        // Another in its place (the lot rebuilt) while the picture stays: no gap.
        w.despawn(start);
        let start = w.spawn(spot(Place::Yard, 160.0, 40.0)).id();
        w.run_system(dots).unwrap();
        let mut q = w.query::<(&MapDot, &UiTransform)>();
        let off = Val::Percent(200.0);
        assert_eq!(
            q.iter(&w).filter(|(_, t)| t.translation.x != off).count(),
            2
        );
        assert_eq!(at(&mut w), [(0, [3000, -7500]), (1, [1000, -2500])]);
        w.despawn(start);
        assert!(at(&mut w).is_empty());
    }
}
