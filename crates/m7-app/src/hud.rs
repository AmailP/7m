//! HUD in Bevy UI: speedometer and rev counter (twin dials, with the gear), the clock and
//! the inclinometer (`instruments`), pedal and steering bars, status line, FPS /
//! physics-rate readout and the live-tuning toasts and the replay tag (the key help is
//! `help`).
//!
//! Every view (`views`) has a HUD of its own: its roots are laid out in the view's HUD
//! camera, and every part a system writes carries the view's `ViewId`, so the systems show
//! each view the car it follows.

use crate::car_view::ViewSettings;
use crate::views::{FrameOf, PerView, Picture, ViewId, Views};
use crate::{PhysRate, SimRes, UiFlags};
use bevy::prelude::*;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_hud).add_systems(
            Update,
            (respawn_dials, update_hud, update_control_hud, ink_bar)
                .chain()
                .in_set(crate::Stage::Hud),
        );
    }
}

// (The dials' scales come from the car: `cars::CarKind::dials`.)
/// Underbody ground force shown as "SCRAPE" [N].
const SCRAPE_N: f64 = 150.0;
/// Speed above which a rear slide is shown as "SLIDE" [m/s] (15 km/h).
const SLIDE_SPEED: f32 = 15.0 / 3.6;

/// "SLIDE" tag: mean rear slip angle [rad] beyond `ffb::REAR_SLIDE_DEG` above 15 km/h.
pub fn rear_sliding(rear_alpha: f32, speed_h: f32) -> bool {
    speed_h > SLIDE_SPEED && rear_alpha.abs().to_degrees() > crate::ffb::REAR_SLIDE_DEG
}
pub(crate) const PANEL: Color = Color::srgba(0.05, 0.06, 0.10, 0.72);
/// A gauge's rim.
pub(crate) const RIM: Color = Color::srgb(0.62, 0.64, 0.70);

/// The HUD's four root nodes, for the touch layer to place or hide (`touch_view::fit_hud`);
/// nothing reads it on the PC.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
#[require(ViewId)]
pub enum HudRoot {
    /// Speedometer and rev counter, bottom left.
    Dials,
    /// Pedal and steering bars, bottom centre.
    Centre,
    /// The clock and the inclinometer, bottom right.
    Instruments,
    /// Status line, fps, toasts and tags, along the top.
    TopBar,
}

#[derive(Component)]
struct Needle;
#[derive(Component)]
struct GearText;
#[derive(Component)]
struct SpeedText;
#[derive(Component)]
struct RpmText;
#[derive(Component)]
enum PedalBar {
    Throttle,
    Brake,
    Handbrake,
}
#[derive(Component)]
struct SteerBar;
/// The top bar's lines stand on the sky itself: dark by day, and from dusk light with a soft dark
/// ground behind them, for the sky is then still bright in the west and dark in the east
/// (`Dusk::dark_sky`).
const INK: Color = Color::srgb(0.1, 0.12, 0.2);

#[derive(Component)]
struct FpsText;
#[derive(Component)]
struct StatusText;
#[derive(Component)]
struct ToastText;
#[derive(Component)]
struct McpText;
#[derive(Component)]
struct ReplayTag;
/// Where the timed run's readout goes (`run_hud` draws it, in egui, with its top at this
/// node's): an empty node in the top bar's column, under the toasts. The circuit, the yard
/// and the coast road.
#[derive(Component)]
pub struct RunSlot;


pub(crate) fn text(s: &str, size: f32, colour: Color) -> (Text, TextFont, TextColor) {
    (
        Text::new(s),
        TextFont {
            font_size: size.into(),
            ..default()
        },
        TextColor(colour),
    )
}

/// A full-width bar through the dial centre, rotated; the coloured child sits at its left
/// end, so rotating the bar moves the mark around the dial.
fn dial_spoke(
    p: &mut ChildSpawnerCommands,
    angle_deg: f32,
    len_pct: f32,
    thick: f32,
    colour: Color,
) -> Entity {
    p.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: px(thick),
            top: Val::Px((DIAL - 6.0) * 0.5 - thick * 0.5),
            left: px(0),
            ..default()
        },
        UiTransform::from_rotation(Rot2::degrees(angle_deg)),
    ))
    .with_children(|c| {
        c.spawn((
            Node {
                width: percent(len_pct),
                height: percent(100),
                ..default()
            },
            BackgroundColor(colour),
        ));
    })
    .id()
}

fn rpm_angle(rpm: f32, d: &crate::cars::Dials) -> f32 {
    -45.0 + 270.0 * (rpm / d.tacho_max).clamp(0.0, 1.0)
}

fn speed_angle(kmh: f32, d: &crate::cars::Dials) -> f32 {
    -45.0 + 270.0 * (kmh / d.speedo_max).clamp(0.0, 1.0)
}

/// The panel that holds the two dials (respawned for another car's scales).
#[derive(Component)]
struct DialPanel;

/// A view's car changed: its dials again with that car's scales.
fn respawn_dials(
    mut commands: Commands,
    sim: Res<SimRes>,
    views: Views,
    // (The car and its generation whose dials each view has.)
    mut shown: Local<PerView<Option<(usize, u32)>>>,
    q: Query<(Entity, &ViewId), With<DialPanel>>,
) {
    for (view, i) in views.iter() {
        let car = &sim.0.cars[i];
        let shown = shown.of(view);
        let now = Some((i, car.car_gen));
        if *shown == now {
            continue;
        }
        let first = shown.is_none();
        *shown = now;
        // (The panel is spawned with the start car's dials.)
        if first && car.kind == crate::cars::CarKind::default() {
            continue;
        }
        let d = car.kind.dials();
        for (e, _) in q.iter().filter(|p| *p.1 == view) {
            commands.entity(e).despawn_related::<Children>();
            commands
                .entity(e)
                .with_children(|p| spawn_dials(p, &d, view));
        }
    }
}

/// Gauge diameter [px], rim included (3 px each side).
pub(crate) const DIAL: f32 = 180.0;
/// A gauge's face, figures and pointers.
pub(crate) const FACE: Color = Color::srgb(0.035, 0.037, 0.05);
pub(crate) const WHITE: Color = Color::srgb(0.95, 0.95, 0.97);
pub(crate) const DIM: Color = Color::srgb(0.7, 0.72, 0.8);
pub(crate) const NEEDLE: Color = Color::srgb(1.0, 0.55, 0.05);

/// A gauge's round face and light rim, empty.
pub(crate) fn gauge_face<'a>(p: &'a mut ChildSpawnerCommands) -> EntityCommands<'a> {
    p.spawn((
        Node {
            width: px(DIAL),
            height: px(DIAL),
            border: UiRect::all(px(3)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(FACE),
        BorderColor::all(RIM),
    ))
}

/// A mark on a ring round the face's centre, from radius `r_in` to `r_out` [px], at
/// `angle_deg` clockwise from 9 o'clock.
pub(crate) fn ring_mark(
    p: &mut ChildSpawnerCommands,
    angle_deg: f32,
    r_in: f32,
    r_out: f32,
    thick: f32,
    colour: Color,
) {
    let r = (DIAL - 6.0) * 0.5;
    p.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: px(r - r_out),
            top: px(r - thick * 0.5),
            width: px(2.0 * r_out),
            height: px(thick),
            ..default()
        },
        UiTransform::from_rotation(Rot2::degrees(angle_deg)),
    ))
    .with_children(|c| {
        c.spawn((
            Node {
                width: px(r_out - r_in),
                height: percent(100),
                ..default()
            },
            BackgroundColor(colour),
        ));
    });
}

/// The ring the dials' numbers stand on, by its radius, and the size of the numbers [px].
const NUMBERS_R: f32 = 60.0;
const NUMBERS_PX: f32 = 14.0;

/// Where the number of `v` stands on a dial to `max`: right and down of the face's centre [px]. (The scale runs clockwise from 45 degrees
/// under 9 o'clock.)
fn number_at(v: f32, max: f32) -> Vec2 {
    let a = (-45.0 + 270.0 * (v / max).clamp(0.0, 1.0)).to_radians();
    -NUMBERS_R * Vec2::new(a.cos(), a.sin())
}

/// The steps of a dial's marks and of its numbers: the ones asked for where the numbers fit, else the next round step (1, 2, 2.5, 4
/// or 5 times a power of ten) whose numbers do and are written without rounding, one that ends on the scale's end before one that
/// does not, with four marks to a number, five at 2.5 and 5. Numbers fit when a gap stays between every two neighbours where they
/// stand, beside or above each other: a quarter of their size, the usual space between words (our choice). A character of the font
/// takes 0.6 of its size, of which a zero leaves 0.065 blank on either side, and its tallest digit is 0.73 high (the font's own
/// figures).
fn steps_that_fit(max: f32, minor: f32, major: f32, number: &impl Fn(f32) -> String) -> (f32, f32) {
    let fits = |step: f32| {
        let width = |v: f32| (0.6 * number(v).len() as f32 - 0.13) * NUMBERS_PX;
        let clear = |(v, next): (f32, f32)| {
            let apart = (number_at(next, max) - number_at(v, max)).abs();
            let between = apart - Vec2::new(0.5 * (width(v) + width(next)), 0.73 * NUMBERS_PX);
            between.max_element() >= 0.25 * NUMBERS_PX
        };
        let last = (max / step + 1e-3).floor() as i32;
        (0..last).map(|k| (k as f32 * step, (k + 1) as f32 * step)).all(clear)
    };
    if fits(major) {
        return (minor, major);
    }
    // (2.5 written in whole numbers would read 2, 5, 8)
    let written = |v: f32| number(v).parse::<f32>().unwrap_or(f32::NAN);
    let exact = |step: f32| 2.0 * written(step) == written(2.0 * step);
    let decade = 10f32.powf(major.log10().floor());
    let round = (0..8).flat_map(|d| [(1.0, 4.0), (2.0, 4.0), (2.5, 5.0), (4.0, 4.0), (5.0, 5.0)].map(|(m, marks)| (m * decade * 10f32.powi(d), marks)));
    let wide: Vec<_> = round.filter(|&(step, _)| step > major && fits(step) && exact(step)).take(4).collect();
    let ends = |step: f32| (max / step - (max / step).round()).abs() < 1e-3;
    let chosen = wide.iter().find(|(step, _)| *step <= max && ends(*step)).or(wide.first());
    chosen.map_or((max, max), |&(step, marks)| (step / marks, step))
}

/// One round gauge in the classic style: black face, light rim, white ticks and numbers
/// on a 270 deg sweep, a red sector from `red_from`. Returns the face, for the needle and
/// the read-outs.
#[allow(clippy::too_many_arguments)]
fn gauge(
    p: &mut ChildSpawnerCommands,
    max: f32,
    minor: f32,
    major: f32,
    number: impl Fn(f32) -> String,
    red_from: Option<f32>,
    unit: &str,
    marker: impl Component,
) -> Entity {
    let (white, dim) = (WHITE, DIM);
    let (minor, major) = steps_that_fit(max, minor, major, &number);
    let angle = |v: f32| -45.0 + 270.0 * (v / max).clamp(0.0, 1.0);
    let mut face = gauge_face(p);
    face.with_children(|d| {
        if let Some(red) = red_from {
            let mut r = red;
            while r <= max {
                dial_spoke(d, angle(r), 12.0, 5.0, Color::srgb(0.95, 0.15, 0.1));
                r += max / 80.0;
            }
        }
        let n = (max / minor + 1e-3).floor() as i32;
        for k in 0..=n {
            let v = k as f32 * minor;
            let is_major = (v / major).fract().abs() < 1e-3;
            let col = if red_from.is_some_and(|r| v >= r) { Color::srgb(1.0, 0.3, 0.2) } else { white };
            dial_spoke(
                d,
                angle(v),
                if is_major { 10.0 } else { 6.0 },
                if is_major { 3.0 } else { 2.0 },
                col,
            );
        }
        // Numbers on a ring inside the ticks.
        let m = (max / major + 1e-3).floor() as i32;
        for k in 0..=m {
            let v = k as f32 * major;
            let label = number(v);
            // (the face is 174 px inside the rim)
            let Vec2 { x, y } = number_at(v, max) + 87.0;
            let w = 0.6 * NUMBERS_PX * label.len() as f32;
            d.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(x - w * 0.5),
                    top: px(y - 9.0),
                    ..default()
                },
                text(&label, NUMBERS_PX, white),
            ));
        }
        // Unit, under the hub.
        d.spawn(Node {
            position_type: PositionType::Absolute,
            top: px(54),
            width: percent(100),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|t| {
            t.spawn(text(unit, 11.0, dim));
        });
    });
    let id = face.id();
    p.commands().entity(id).insert(marker);
    id
}

#[derive(Component)]
struct Tacho;
#[derive(Component)]
struct Speedo;
#[derive(Component)]
struct SpeedNeedle;

/// The minimap's side: this share of the HUD's height [%], within these bounds [px] (a
/// choice: small enough to stay clear of the clock and the inclinometer with the telemetry
/// panel open).
const MAP_SHARE: f32 = 25.0;
const MAP_MIN: f32 = 120.0;
const MAP_MAX: f32 = 240.0;

/// The minimap's side in a HUD of height `h` [px].
// (Read by `try_card`'s layout test.)
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn map_side(h: f32) -> f32 {
    (MAP_SHARE / 100.0 * h).clamp(MAP_MIN, MAP_MAX)
}

/// The corner panels' distance from the window's edges [px]: the dials, the pedals, the
/// clock and inclinometer (and the cards drawn beside them, `qr`, `try_card`).
pub(crate) const MARGIN: f32 = 16.0;
/// The corner panels' padding round their dials [px].
const PANEL_PAD: f32 = 10.0;
/// The top bar: its distance from the top and from the sides, the gap between its rows,
/// and its text (the status line, the fps block) [px].
const BAR_TOP: f32 = 8.0;
pub(crate) const BAR_SIDE: f32 = 12.0;
const BAR_GAP: f32 = 4.0;
const BAR_TEXT: f32 = 14.0;
/// The minimap hangs this far under the fps block [px]; the MCP tag under it, its text
/// and its padding above and below.
const MAP_HANG: f32 = 6.0;
const MCP_TEXT: f32 = 12.0;
const MCP_PAD: f32 = 2.0;
/// A text line's height as a share of its size. Assumed: Bevy's default, which the HUD's
/// `text` leaves as it is.
// (Read by `try_card`'s layout test.)
#[cfg_attr(not(test), allow(dead_code))]
const LINE: f32 = 1.2;

/// Between the two dials, and from them to the dash's column [px].
const DIAL_GAP: f32 = 10.0;

/// The height of the bottom corner panels that hold dials (speedometer and rev counter
/// left, clock and inclinometer right) [px]. The pedals' panel between them is lower.
pub(crate) const DIAL_PANEL_H: f32 = DIAL + 2.0 * PANEL_PAD;

/// The lowest the top right column reaches in a HUD of height `h` [px from the top]: the
/// status line, the fps block, the minimap and the MCP tag under it. For what is laid out
/// beside the HUD without reading its nodes (`try_card`). The rows are the most there
/// are: three in the fps block (rate, scene, route), and two of the status line, which
/// wraps in a narrow window (assumed: two rows at 900 px wide, not measured).
// (Read by `try_card`'s layout test.)
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn right_column_bottom(h: f32) -> f32 {
    const STATUS_ROWS: f32 = 2.0;
    const FPS_ROWS: f32 = 3.0;
    BAR_TOP
        + STATUS_ROWS * BAR_TEXT * LINE
        + BAR_GAP
        + FPS_ROWS * BAR_TEXT * LINE
        + MAP_HANG
        + map_side(h)
        + BAR_GAP
        + MCP_TEXT * LINE
        + 2.0 * MCP_PAD
}

/// How far above the HUD's bottom edge the clock and inclinometer panel and the clock's
/// hint over it end [px]: what sits above them starts here.
pub(crate) fn instruments_clear() -> f32 {
    MARGIN + DIAL_PANEL_H - PANEL_PAD + crate::instruments::hint_rise()
}

/// The car's arrow on it: its length and width, as shares of the side.
const ARROW: Vec2 = Vec2::new(0.065, 0.09);
/// The dark outline's arrow, this much larger round the car; the picture just holds it.
const OUTLINE: f32 = 1.35;

/// The arrow that marks the car on its minimap: an arrowhead up, notched at the back, gold
/// with a dark outline (the colours of the map's tone curve: they are laid over it).
fn arrow_image() -> Image {
    crate::instruments::smooth_image(64, |x, y| {
        // (`across`: 1 at the back's corners; the notch is at 0.4 of the way back)
        let inside = |k: f32| {
            let across = x.abs() * ARROW.y / ARROW.x / k;
            let up = y / k;
            across <= 0.5 * (1.0 - up) && up >= -0.4 - 0.6 * across
        };
        if inside(1.0 / OUTLINE) {
            Some([0.788, 0.686, 0.341])
        } else {
            inside(1.0).then_some([0.055, 0.067, 0.106])
        }
    })
}

/// A player's minimap: the view `map`'s picture in a frame, the car's arrow over its
/// middle (the map turns with the car) and the compass.
fn spawn_minimap(
    p: &mut ChildSpawnerCommands,
    map: Entity,
    picture: &Picture,
    arrow: &Handle<Image>,
    needle: &Handle<Image>,
) {
    p.spawn((
        Node {
            width: vh(MAP_SHARE),
            min_width: px(MAP_MIN),
            max_width: px(MAP_MAX),
            height: vh(MAP_SHARE),
            min_height: px(MAP_MIN),
            max_height: px(MAP_MAX),
            padding: UiRect::all(px(3)),
            border_radius: BorderRadius::all(px(8)),
            display: Display::None,
            ..default()
        },
        BackgroundColor(PANEL),
        FrameOf(map),
    ))
    .with_children(|f| {
        let side = 100.0 * OUTLINE * ARROW.y;
        f.spawn((
            Node {
                width: percent(100),
                height: percent(100),
                border_radius: BorderRadius::all(px(5)),
                overflow: Overflow::clip(),
                ..default()
            },
            picture.node(map),
            children![(
                Node {
                    position_type: PositionType::Absolute,
                    left: percent(50.0 - 0.5 * side),
                    top: percent(50.0 - 0.5 * side),
                    width: percent(side),
                    height: percent(side),
                    ..default()
                },
                ImageNode::new(arrow.clone()),
                // (over the starts' dots, `start_arrow`)
                ZIndex(1),
            )],
        ));
        crate::instruments::spawn_compass(f, map, needle);
    });
}

/// Every view's HUD, laid out in its HUD camera.
fn spawn_hud(
    mut commands: Commands,
    huds: Query<(Entity, &ViewId), With<crate::camera::HudCamera>>,
    maps: Query<(&ViewId, Entity, &Picture), With<crate::minimap::MinimapMode>>,
    mut images: ResMut<Assets<Image>>,
) {
    let needle = images.add(crate::instruments::needle_image());
    let arrow = images.add(arrow_image());
    let dash = crate::dash::DashImages::new(&mut images);
    let ball_mask = images.add(crate::instruments::ball_mask_image());
    for (cam, view) in &huds {
        let map = maps.iter().find(|m| m.0 == view);
        let map = map.map(|(_, map, picture)| (map, picture, &arrow, &needle));
        spawn_dial_panel(&mut commands, *view, cam, &dash);
        spawn_rest(&mut commands, *view, cam, map, &ball_mask);
    }
}

/// Bottom-left: speedometer and rev counter side by side, as on the car's dash (the start
/// car's scales, the roadster's; `respawn_dials` changes them with the car). Beside them,
/// the dash's lamp and knobs (`dash`).
fn spawn_dial_panel(
    commands: &mut Commands,
    view: ViewId,
    cam: Entity,
    dash: &crate::dash::DashImages,
) {
    let dials = crate::cars::CarKind::default().dials();
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(MARGIN),
                bottom: px(MARGIN),
                padding: UiRect::all(px(PANEL_PAD)),
                column_gap: px(DIAL_GAP),
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(px(12)),
                ..default()
            },
            BackgroundColor(PANEL),
            HudRoot::Dials,
            view,
            UiTargetCamera(cam),
        ))
        .with_children(|p| {
            p.spawn((
                Node {
                    column_gap: px(DIAL_GAP),
                    align_items: AlignItems::Center,
                    ..default()
                },
                DialPanel,
                view,
            ))
            .with_children(|p| spawn_dials(p, &dials, view));
            crate::dash::spawn(p, dash, view);
            crate::dash::spawn_between(p, dash, view, PANEL_PAD, 2.0 * DIAL + DIAL_GAP);
        });
}

/// The speedometer and the rev counter with a car's scales.
fn spawn_dials(p: &mut ChildSpawnerCommands, dials: &crate::cars::Dials, view: ViewId) {
    let white = Color::srgb(0.95, 0.95, 0.97);
    let dim = Color::srgb(0.7, 0.72, 0.8);
    let needle_col = Color::srgb(1.0, 0.55, 0.05);
    {
        {
            let minor = dials.speedo_major / 4.0;
            let speedo = gauge(p, dials.speedo_max, minor, dials.speedo_major, |v| format!("{v:.0}"), None, "km/h", Speedo);
            p.commands().entity(speedo).with_children(|d| {
                let n = dial_spoke(d, speed_angle(0.0, dials), 48.0, 4.0, needle_col);
                d.commands().entity(n).insert((SpeedNeedle, view));
                // Digital read-out at the bottom of the face.
                d.spawn(Node {
                    position_type: PositionType::Absolute,
                    top: px(122),
                    width: percent(100),
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|t| {
                    t.spawn((text("0", 22.0, white), SpeedText, view));
                });
            });
            let tacho = gauge(
                p,
                dials.tacho_max,
                500.0,
                1000.0,
                |v| format!("{:.0}", v / 1000.0),
                Some(dials.redline),
                "rpm x1000",
                Tacho,
            );
            p.commands().entity(tacho).with_children(|d| {
                let n = dial_spoke(d, rpm_angle(0.0, dials), 48.0, 4.0, needle_col);
                d.commands().entity(n).insert((Needle, view));
                // Gear in the middle of the bottom gap, rpm under it.
                d.spawn(Node {
                    position_type: PositionType::Absolute,
                    top: px(112),
                    width: percent(100),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|t| {
                    t.spawn((text("1", 28.0, Color::srgb(1.0, 0.85, 0.2)), GearText, view));
                    t.spawn((text("0 rpm", 11.0, dim), RpmText, view));
                });
            });
        }
    }
}

fn spawn_rest(
    commands: &mut Commands,
    view: ViewId,
    cam: Entity,
    minimap: Option<(Entity, &Picture, &Handle<Image>, &Handle<Image>)>,
    ball_mask: &Handle<Image>,
) {
    // Bottom-centre: pedals and steering.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: px(MARGIN),
                left: percent(50),
                margin: UiRect::left(px(-120)),
                width: px(240),
                padding: UiRect::all(px(PANEL_PAD)),
                flex_direction: FlexDirection::Column,
                row_gap: px(6),
                border_radius: BorderRadius::all(px(12)),
                ..default()
            },
            BackgroundColor(PANEL),
            HudRoot::Centre,
            view,
            UiTargetCamera(cam),
        ))
        .with_children(|p| {
            p.spawn(Node {
                height: px(90),
                column_gap: px(14),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|row| {
                for (kind, col, label) in [
                    (PedalBar::Throttle, Color::srgb(0.2, 0.9, 0.3), "THR"),
                    (PedalBar::Brake, Color::srgb(0.95, 0.2, 0.15), "BRK"),
                    (PedalBar::Handbrake, Color::srgb(1.0, 0.6, 0.1), "HB"),
                ] {
                    row.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: px(2),
                        ..default()
                    })
                    .with_children(|col_node| {
                        col_node
                            .spawn((
                                Node {
                                    width: px(22),
                                    height: px(70),
                                    justify_content: JustifyContent::FlexEnd,
                                    flex_direction: FlexDirection::Column,
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.15, 0.16, 0.22)),
                            ))
                            .with_children(|bar| {
                                bar.spawn((
                                    Node {
                                        width: percent(100),
                                        height: percent(0),
                                        ..default()
                                    },
                                    BackgroundColor(col),
                                    kind,
                                    view,
                                ));
                            });
                        col_node.spawn(text(label, 11.0, Color::srgb(0.7, 0.72, 0.8)));
                    });
                }
            });
            // Steering bar: centre marker and a fill from the centre.
            p.spawn((
                Node {
                    width: percent(100),
                    height: px(12),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.15, 0.16, 0.22)),
            ))
            .with_children(|b| {
                b.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: percent(50),
                        width: percent(0),
                        height: percent(100),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.3, 0.7, 1.0)),
                    SteerBar,
                    view,
                ));
                b.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: percent(50),
                        width: px(2),
                        height: percent(100),
                        ..default()
                    },
                    BackgroundColor(Color::WHITE),
                ));
            });
            p.spawn((
                text("steer", 11.0, Color::srgb(0.7, 0.72, 0.8)),
                Node {
                    align_self: AlignSelf::Center,
                    ..default()
                },
            ));
        });

    // Bottom-right: the clock and the inclinometer, beside each other as the dials on the
    // left.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(MARGIN),
                bottom: px(MARGIN),
                padding: UiRect::all(px(PANEL_PAD)),
                column_gap: px(10),
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(px(12)),
                ..default()
            },
            BackgroundColor(PANEL),
            HudRoot::Instruments,
            view,
            UiTargetCamera(cam),
        ))
        .with_children(|p| crate::instruments::spawn(p, ball_mask, view));

    // The top bar is one column in the normal flow, so nothing in it can overlap whatever
    // the window width: the status line (left, wrapping if it must), the fps / physics
    // and road block (right, below it), the toasts (centred, below both) and the replay
    // tag. Under the fps block, out of the flow (the toasts and the timed run keep their
    // places), hang the minimap and the MCP tag.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(BAR_TOP),
                left: px(BAR_SIDE),
                right: px(BAR_SIDE),
                flex_direction: FlexDirection::Column,
                row_gap: px(BAR_GAP),
                ..default()
            },
            HudRoot::TopBar,
            view,
            UiTargetCamera(cam),
        ))
        .with_children(|bar| {
            bar.spawn((
                Node {
                    align_self: AlignSelf::FlexStart,
                    ..default()
                },
                text("", BAR_TEXT, INK),
                BoxShadow::default(),
                StatusText,
                view,
            ));
            bar.spawn(Node {
                align_self: AlignSelf::FlexEnd,
                ..default()
            })
            .with_children(|r| {
                r.spawn((
                    text("fps", BAR_TEXT, INK),
                    TextLayout::justify(Justify::Right),
                    BoxShadow::default(),
                    FpsText,
                    view,
                ));
                r.spawn(Node {
                    position_type: PositionType::Absolute,
                    top: percent(100),
                    right: px(0),
                    margin: UiRect::top(px(MAP_HANG)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    row_gap: px(BAR_GAP),
                    ..default()
                })
                .with_children(|h| {
                    if let Some((map, picture, arrow, needle)) = minimap {
                        spawn_minimap(h, map, picture, arrow, needle);
                    }
                    h.spawn((
                        Node {
                            padding: UiRect::axes(px(6), px(MCP_PAD)),
                            border_radius: BorderRadius::all(px(4)),
                            display: Display::None,
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.15, 0.55, 0.25)),
                        McpText,
                        children![text("MCP", MCP_TEXT, Color::WHITE)],
                    ));
                });
            });
            bar.spawn(Node {
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|p| {
                p.spawn((
                    Node {
                        padding: UiRect::axes(px(12), px(6)),
                        border_radius: BorderRadius::all(px(8)),
                        display: Display::None,
                        ..default()
                    },
                    BackgroundColor(PANEL),
                    ToastText,
                    view,
                ))
                .with_children(|t| {
                    t.spawn(text("", 16.0, Color::srgb(1.0, 0.85, 0.3)));
                });
            });
            // The timed run's place (circuit, yard, coast road), under the toasts: `run_hud` draws
            // there.
            bar.spawn((
                Node {
                    width: percent(100),
                    height: px(0),
                    ..default()
                },
                RunSlot,
                view,
            ));
            bar.spawn(Node {
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|p| {
                p.spawn((
                    Node {
                        padding: UiRect::axes(px(14), px(5)),
                        border_radius: BorderRadius::all(px(6)),
                        display: Display::None,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.75, 0.08, 0.06, 0.88)),
                    ReplayTag,
                    view,
                ))
                .with_children(|t| {
                    t.spawn(text("REPLAY", 20.0, Color::WHITE));
                });
            });
        });
}

/// What the HUD shows: the live car, or the replayed snapshot while paused.
struct Shown {
    rpm: f32,
    gear: i32,
    speed_kmh: f32,
    thr: f32,
    brk: f32,
    hb: f32,
    steer: f32,
    slide: bool,
    contact: bool,
    scrape: bool,
}

impl Shown {
    fn live(c: &crate::sim_car::SimCar) -> Shown {
        let t = c.car.telemetry();
        let vel = c.car.velocity();
        let speed_h = (vel.x * vel.x + vel.z * vel.z).sqrt() as f32;
        Shown {
            rpm: t.rpm as f32,
            gear: t.gear,
            speed_kmh: (t.speed.abs() * 3.6) as f32,
            thr: c.controls.throttle as f32,
            brk: c.controls.brake as f32,
            hb: c.controls.handbrake as f32,
            steer: c.controls.steer as f32,
            slide: rear_sliding(crate::ffb::rear_slip(t).0, speed_h),
            contact: c.stats.active > 0,
            scrape: t.underbody_force > SCRAPE_N,
        }
    }

    fn replay(v: &crate::rewind::View) -> Shown {
        use crate::rewind::ch;
        let c = &v.ch;
        Shown {
            rpm: c[ch::RPM],
            gear: c[ch::GEAR].round() as i32,
            speed_kmh: c[ch::SPEED].abs(),
            thr: c[ch::THR],
            brk: c[ch::BRK],
            hb: c[ch::HB],
            steer: c[ch::STEER],
            slide: v.sliding,
            contact: c[ch::CONTACT] > 0.5,
            scrape: c[ch::UNDERBODY] as f64 > SCRAPE_N,
        }
    }
}

/// "REPLAY  -12.3 s  0.5x", plus "paused" when not playing (ASCII: the HUD font has no
/// minus or times sign).
pub fn replay_tag(rel_s: f64, speed: f64, playing: bool) -> String {
    let t = format!("{:.1}", rel_s.abs());
    let sign = if rel_s < -0.05 { "-" } else { "" };
    let sp = if speed < 0.3 {
        "0.25"
    } else if speed < 0.6 {
        "0.5"
    } else {
        "1"
    };
    format!(
        "REPLAY  {sign}{t} s  {sp}x{}",
        if playing { "" } else { "  paused" }
    )
}

/// The input named on the status line. On the PC: `gather_input`'s own word for it
/// ("keyboard", "pad", "touch" or the wheel). On the touch layer (`touch`) the source the
/// player is using: a wheel by its name; touch while a finger drives or while the overlay
/// shows (`overlay`: it shows after a touch and hides on a key or a controller); otherwise
/// "controller" for a pad and "keyboard".
pub fn input_label(active: &str, touch: bool, overlay: bool) -> String {
    if !touch || active.starts_with("wheel") || active == "touch" {
        active.to_string()
    } else if overlay {
        "touch".to_string()
    } else if active == "pad" {
        "controller".to_string()
    } else {
        active.to_string()
    }
}

/// What the status line names, gathered from the car's file, the sim and the input
/// (`status_line` words it). Every car alike: what a car shows comes from its file
/// (its name, its engines, its options' roles, a transfer case).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// The car's name (`CarKind::label`).
    pub car: &'static str,
    /// The engine fitted, and its key's hint where the car has more than one (" (E)").
    pub engine: String,
    pub engine_key: String,
    /// The car's options that matter while driving it (`Role::status_word`), in the
    /// file's order: the word, the choice and a key's hint (the roof's).
    pub options: Vec<(&'static str, String, String)>,
    /// What the line says of the 4x4 lever (None: no transfer case).
    pub transfer: Option<&'static str>,
    /// The input in use (`input_label`) with the wheel's force feedback (" FFB on").
    pub input: String,
    /// The input aids (None: driving with a wheel, which has none).
    pub aids: Option<bool>,
    /// What is not at its default (`changed_items`; empty: everything is).
    pub changed: Vec<String>,
    pub paused: bool,
    pub contact: bool,
    pub scrape: bool,
    pub slide: bool,
    /// The touch layer: no keys to hint at, the help is the menu's.
    pub touch: bool,
}

/// The car's part of the status line, from its file: its name, the engine (with
/// its key where it has more than one), the options that matter while driving it, the 4x4
/// lever; `key` gives an action's key hint (" (L)"). The rest is left empty.
pub fn car_status(
    c: &crate::sim_car::SimCar,
    key: &dyn Fn(crate::controls::Function) -> String,
    touch: bool,
) -> Status {
    use crate::cars::options;
    let options = c
        .kind
        .options()
        .iter()
        .enumerate()
        .filter_map(|(i, o)| {
            let word = o.does.status_word()?;
            let choice = options::current(c, i)?;
            let name = options::choices(c, i).into_iter().nth(choice)?.0;
            // (The roof moves on the car's own control.)
            let k = if o.does == options::Role::Roof {
                key(crate::controls::Function::CarControl)
            } else {
                String::new()
            };
            Some((word, name, k))
        })
        .collect();
    Status {
        car: c.kind.label(),
        engine: c.car.params().engine.name.to_string(),
        // (The engine key only where there is a swap.)
        engine_key: if c.kind.engine_swap() {
            key(crate::controls::Function::Engine)
        } else {
            String::new()
        },
        options,
        transfer: crate::transfer_lever::status_word(c),
        input: String::new(),
        aids: None,
        changed: vec![],
        paused: false,
        contact: false,
        scrape: false,
        slide: false,
        touch,
    }
}

/// The frame rate and the physics rate as the HUD shows them: held for half a second at a
/// time, in columns of fixed width, so the line does not shake as the figures change.
#[derive(Default)]
pub struct RateShown {
    at: Option<f64>,
    text: String,
}

impl RateShown {
    /// How long a reading stays [s].
    const HOLD_S: f64 = 0.5;

    pub fn line(&mut self, now: f64, fps: f64, hz: f64) -> &str {
        if self.at.is_none_or(|t| now - t >= Self::HOLD_S || now < t) {
            self.at = Some(now);
            self.text = rate_line(fps, hz);
        }
        &self.text
    }
}

/// The colour of the top bar's lines, and their ground.
fn ink_bar(
    // (Not there in a bare test app.)
    dusk: Option<Res<crate::dusk::Dusk>>,
    mut lines: Query<(&mut TextColor, &mut BoxShadow), Or<(With<FpsText>, With<StatusText>)>>,
) {
    let (ink, ground) = if dusk.is_some_and(|d| d.dark_sky()) {
        (WHITE, BoxShadow::new(PANEL, px(0), px(0), px(4), px(5)))
    } else {
        (INK, BoxShadow::default())
    };
    for (mut c, mut g) in &mut lines {
        c.set_if_neq(TextColor(ink));
        g.set_if_neq(ground.clone());
    }
}

/// "  96 fps | physics 1000 Hz": the figures right-aligned in four places each.
pub fn rate_line(fps: f64, hz: f64) -> String {
    format!("{:>4.0} fps | physics {:>4.0} Hz", fps, hz)
}

/// The status line: the car and its engine, the options that matter for it, the input
/// and the aids, what is not at its default, the warnings, and the help key (on the PC).
pub fn status_line(s: &Status) -> String {
    let key = |h: &str| if s.touch { String::new() } else { h.to_string() };
    let mut p = vec![s.car.to_string(), format!("{}{}", s.engine, key(&s.engine_key))];
    for (word, choice, k) in &s.options {
        p.push(format!("{word} {choice}{}", key(k)));
    }
    // (On the PC the dash's 4X4 lamp shows the lever, `dash`.)
    if let (Some(t), true) = (s.transfer, s.touch) {
        p.push(t.to_string());
    }
    p.push(s.input.clone());
    // (On the PC the dash's lamp shows the aids, `dash`.)
    if let (Some(a), true) = (s.aids, s.touch) {
        p.push(format!("aids {}", if a { "ON" } else { "OFF" }));
    }
    if !s.changed.is_empty() {
        p.push(format!("changed: {}", s.changed.join(", ")));
    }
    for (on, tag) in [
        (s.paused, "PAUSED"),
        (s.contact, "CONTACT"),
        (s.scrape, "SCRAPE"),
        (s.slide, "SLIDE"),
    ] {
        if on {
            p.push(tag.to_string());
        }
    }
    if !s.touch {
        p.push("H help".to_string());
    }
    p.join(" | ")
}

/// What is not at its default, for the status line's "changed:" item: the setup's values
/// changed from the car's defaults (as the drawer's "Changed from default" lists them),
/// and on the PC the body view (the touch layer has no control for it).
pub fn changed_items(setup: usize, body: crate::car_view::BodyMode, touch: bool) -> Vec<String> {
    let mut v = vec![];
    match setup {
        0 => {}
        1 => v.push("1 setup value".to_string()),
        n => v.push(format!("{n} setup values")),
    }
    if !touch && body != crate::car_view::BodyMode::Solid {
        v.push(format!("body {}", body.label()));
    }
    v
}

/// The setup's values changed from the car's defaults, counted again only when one of
/// them changes (the count asks for the car's factory parameters).
#[derive(Default)]
struct SetupChanged {
    kind: Option<crate::cars::CarKind>,
    values: Vec<f64>,
    count: usize,
}

impl SetupChanged {
    fn count(&mut self, kind: crate::cars::CarKind, p: &m7_physics::CarParams) -> usize {
        let values: Vec<f64> = crate::tuning::for_car(kind, p).map(|(_, t)| (t.get)(p)).collect();
        if self.kind != Some(kind) || self.values != values {
            let def = crate::setups::defaults(kind, p);
            self.count = crate::tuning::for_car(kind, p)
                .filter(|(_, t)| crate::setups::differs(t, p, def.of(t)))
                .count();
            self.kind = Some(kind);
            self.values = values;
        }
        self.count
    }
}

/// Where the open world's bricks come from (`world_source`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldSource {
    /// Over the network.
    Online,
    /// A folder on this computer.
    Folder,
    /// A zip of scene bricks on this computer.
    Zip,
}

/// The scene readout's line: "world | from a folder | format v12 (scene bricks)". `stale`:
/// a list of the bricks was taken from the cache because the network did not answer.
pub fn scene_label(key: &str, source: WorldSource, stale: bool, format: &str) -> String {
    let from = match (source, stale) {
        (WorldSource::Online, false) => "online",
        (WorldSource::Online, true) => "offline: cached copy",
        (WorldSource::Folder, _) => "from a folder",
        (WorldSource::Zip, _) => "from a zip",
    };
    format!("{key} | {from} | format {format} (scene bricks)")
}

/// The scene readout's line (none on the lot), worked out again only when the scene changes
/// or, on the world scene, once a second (whether the network answered: `download_at` takes
/// the fetcher's lock, which a download holds while it trims the cache).
#[derive(Default)]
pub struct SceneLine {
    /// (the scene and its count, as the globe opens another source's world in the same scene;
    /// when it was asked)
    key: Option<(crate::scene::SceneId, u32)>,
    asked: Option<bevy::platform::time::Instant>,
    line: Option<String>,
}

impl SceneLine {
    fn get(&mut self, s: &crate::sim::Sim) -> Option<&str> {
        let key = (s.scene, s.scene_gen);
        let old = self.asked.is_none_or(|t| s.world.is_some() && t.elapsed().as_secs_f32() >= 1.0);
        if self.key != Some(key) || old {
            self.line = s.world.as_ref().map(|w| {
                let (source, stale) = world_source(&w.root);
                scene_label(&ascii(s.scene.key()), source, stale, m7_scene::bricks::FOLDER)
            });
            self.key = Some(key);
            self.asked = Some(bevy::platform::time::Instant::now());
        }
        self.line.as_deref()
    }
}

/// Where the bricks of the world read from `root` come from, and whether they may be out of
/// date.
fn world_source(root: &std::path::Path) -> (WorldSource, bool) {
    match crate::world_fetch::download_at(root) {
        Some(stale) => (WorldSource::Online, stale),
        None if root.is_file() => (WorldSource::Zip, false),
        None => (WorldSource::Folder, false),
    }
}

/// Write a HUD text only when it changes, so a text that holds still is not laid out
/// again.
fn put(t: &mut Mut<Text>, s: String) {
    if t.0 != s {
        t.0 = s;
    }
}

/// The REPLAY tag (and the replayed-input panel) shows while replaying, unless the pause
/// is only a card's own (`ui_pause_only`, `esc::CardPause`): no replay was asked for.
pub fn replay_tag_shows(replaying: bool, ui_pause_only: bool) -> bool {
    replaying && !ui_pause_only
}

#[allow(clippy::type_complexity)]
fn update_hud(
    sim: Res<SimRes>,
    rate: Res<PhysRate>,
    flags: Res<UiFlags>,
    view: Res<ViewSettings>,
    wheel: Res<crate::wheel::WheelState>,
    rewind: Res<crate::replay::Rewind>,
    // (The touch layer's switches and its help picture's pause: not there in a bare test
    // app.)
    touch: Option<Res<crate::touch_view::TouchMode>>,
    // (A card's own pause: no replay was asked for.)
    cards: crate::esc::CardPause,
    views: Views,
    // (What changed from each view's car's defaults; the scene's line and the rates are the
    // same in every view.)
    (mut setup_changed, mut scene_line, mut rate_shown, real): (
        Local<PerView<SetupChanged>>,
        Local<SceneLine>,
        Local<RateShown>,
        Res<Time<Real>>,
    ),
    mut q_needles: ParamSet<(
        Query<(&ViewId, &mut UiTransform), With<Needle>>,
        Query<(&ViewId, &mut UiTransform), With<SpeedNeedle>>,
    )>,
    mut q_text: ParamSet<(
        Query<(&ViewId, &mut Text), With<GearText>>,
        Query<(&ViewId, &mut Text), With<SpeedText>>,
        Query<(&ViewId, &mut Text), With<RpmText>>,
        Query<(&ViewId, &mut Text), With<FpsText>>,
        Query<(&ViewId, &mut Text), With<StatusText>>,
        Query<&mut Text>,
    )>,
    mut q_nodes: ParamSet<(
        Query<(&ViewId, &PedalBar, &mut Node)>,
        Query<(&ViewId, &mut Node), With<SteerBar>>,
        Query<(&ViewId, &mut Node, &Children), With<ReplayTag>>,
    )>,
) {
    let _t = crate::bench::timer(crate::bench::Slot::Hud);
    let on_touch = touch.as_ref().is_some_and(|t| t.enabled);
    let overlay = touch.as_ref().is_some_and(|t| t.visible);
    let s = &sim.0;
    let pause_only = cards.ours();
    let tag = replay_tag_shows(rewind.active, pause_only).then(|| {
        if rewind.leaving() {
            return "loading the ground".to_string();
        }
        let mut t = replay_tag(
            rewind.cursor_rel(),
            rewind.head.speed(),
            rewind.head.playing,
        );
        // At the recording's start: why it goes no further back.
        if let Some(c) = rewind.starts_after().filter(|_| rewind.at_start()) {
            t = format!("{t}  recorded {}", c.since());
        }
        if rewind.ground_missing {
            t += "  loading the ground";
        }
        t
    });
    for (id, i) in views.iter() {
        let car = &s.cars[i];
        let v = match rewind.shown_of(i) {
            Some(r) => Shown::replay(r),
            None => Shown::live(car),
        };
        let dials = car.kind.dials();
        for (_, mut tr) in q_needles.p0().iter_mut().filter(|p| *p.0 == id) {
            tr.rotation = Rot2::degrees(rpm_angle(v.rpm, &dials));
        }
        for (_, mut tr) in q_needles.p1().iter_mut().filter(|p| *p.0 == id) {
            tr.rotation = Rot2::degrees(speed_angle(v.speed_kmh, &dials));
        }
        for (_, mut x) in q_text.p0().iter_mut().filter(|p| *p.0 == id) {
            put(&mut x, gear_name(v.gear));
        }
        for (_, mut x) in q_text.p1().iter_mut().filter(|p| *p.0 == id) {
            put(&mut x, format!("{:.0}", v.speed_kmh));
        }
        for (_, mut x) in q_text.p2().iter_mut().filter(|p| *p.0 == id) {
            put(&mut x, format!("{:>4.0} rpm", v.rpm));
        }
        for (_, mut x) in q_text.p3().iter_mut().filter(|p| *p.0 == id) {
            let mut fps = rate_shown
                .line(real.elapsed_secs_f64(), rate.fps, rate.hz)
                .to_string();
            // Scenes from a file or the bricks: the scene and where it comes from; road
            // scenes: where the car is and what lies ahead (the HUD font has ASCII only).
            if let Some(l) = scene_line.get(s) {
                fps = format!("{fps}\n{l}");
            }
            let route = match rewind.shown_of(i) {
                Some(v) => {
                    let f = v.chassis.q * Vec3::X;
                    s.route_readout_at([v.world[0], v.world[2]], (-f.z).atan2(f.x) as f64)
                }
                None => s.route_readout(i),
            };
            if let Some(r) = route {
                // (Cut short with an ellipsis so it stays on one line in a narrow window.)
                let mut line = ascii(&r);
                if line.len() > 72 {
                    line.truncate(69);
                    line.push_str("...");
                }
                fps = format!("{fps}\n{line}");
            }
            put(&mut x, fps);
        }
        let key = |a| wheel.keys.hint(a);
        let with_wheel = wheel.active.starts_with("wheel");
        let status = Status {
            input: format!(
                "{}{}",
                input_label(&wheel.active, on_touch, overlay),
                wheel.ffb_label
            ),
            aids: (!with_wheel).then_some(s.aids.traction),
            changed: changed_items(
                setup_changed.of(id).count(car.kind, car.car.params()),
                view.body_mode,
                on_touch,
            ),
            // Paused = replaying: the REPLAY tag says it.
            paused: flags.paused && !rewind.active,
            contact: v.contact,
            scrape: v.scrape,
            slide: v.slide,
            ..car_status(car, &key, on_touch)
        };
        let line = status_line(&status);
        for (_, mut x) in q_text.p4().iter_mut().filter(|p| *p.0 == id) {
            put(&mut x, line.clone());
        }
        for (_, k, mut n) in q_nodes.p0().iter_mut().filter(|p| *p.0 == id) {
            let x = match k {
                PedalBar::Throttle => v.thr,
                PedalBar::Brake => v.brk,
                PedalBar::Handbrake => v.hb,
            };
            n.height = percent(x * 100.0);
        }
        for (_, mut n) in q_nodes.p1().iter_mut().filter(|p| *p.0 == id) {
            let st = v.steer;
            n.width = percent(st.abs() * 50.0);
            n.left = percent(if st < 0.0 { 50.0 + st * 50.0 } else { 50.0 });
        }
        for (_, mut n, children) in q_nodes.p2().iter_mut().filter(|p| *p.0 == id) {
            n.display = if tag.is_some() {
                Display::Flex
            } else {
                Display::None
            };
            if let (Some(tag), Some(c)) = (&tag, children.first()) {
                if let Ok(mut x) = q_text.p5().get_mut(*c) {
                    put(&mut x, tag.clone());
                }
            }
        }
    }
}

/// A gear's name on the HUD.
fn gear_name(g: i32) -> String {
    match g {
        -1 => "R".to_string(),
        0 => "N".to_string(),
        g => g.to_string(),
    }
}

/// What a gearbox without synchromesh is doing, for the HUD (None: in gear, nothing to
/// say; always None for a gearbox with synchromesh). A change in progress with its stage
/// and the time it has taken; the lever held in neutral, with the speed the gearbox input
/// turns at and the speeds the gears either side need (what a driver matching the revs
/// himself goes by); gears grinding.
pub fn shift_note(car: &m7_physics::Car) -> Option<String> {
    use m7_physics::driveline::{DogStage, ShiftPhase};
    let p = car.params();
    p.driveline.crash_box.as_ref()?;
    let gb = car.gearbox();
    let t = car.telemetry();
    let grind = if gb.grind_rate > 0.0 { "  GRINDING" } else { "" };
    // The speed a gear's input needs at this road speed [rpm] (the driven wheels').
    let wheels = 0.5 * (t.wheels[2].spin_speed + t.wheels[3].spin_speed);
    let needs = |g: i32| {
        p.driveline
            .overall_ratio(g)
            .map(|r| (wheels * r).abs() * 60.0 / std::f64::consts::TAU)
    };
    match gb.phase {
        ShiftPhase::Dog { stage, total, up, from, assist, .. } => {
            let what = match (stage, assist, up) {
                (DogStage::Declutch, ..) => "clutch in",
                (DogStage::Match, _, true) => "clutch out in neutral, revs falling",
                (DogStage::Match, _, false) => "clutch out in neutral, blip",
                (DogStage::Release, ..) => "clutch in again",
                (DogStage::Wait, ..) => "waiting for the speeds to meet",
                (DogStage::Push, true, _) => "into gear",
                (DogStage::Push, false, _) => "pushing the lever",
            };
            Some(format!(
                "SHIFT {} > {}: {what}  {total:.1} s{grind}",
                gear_name(from),
                gear_name(gb.target)
            ))
        }
        ShiftPhase::NeutralHeld { from } => {
            let mut s = format!("NEUTRAL  gearbox input {:.0} rpm", t.gearbox_input_rpm.abs());
            for g in [from + 1, from - 1] {
                if let (true, Some(n)) = (g >= 1, needs(g)) {
                    s += &format!("  |  {} needs {n:.0}", gear_name(g));
                }
            }
            Some(s + grind)
        }
        _ if gb.grind_rate > 0.0 => Some("GRINDING".to_string()),
        _ => None,
    }
}

/// A refused change in words (`Telemetry::shift_refusal`).
pub fn refusal_note(code: i32) -> Option<&'static str> {
    match code {
        1 => Some("SHIFT REFUSED: that gear would over-rev the engine at this speed"),
        2 => Some("SHIFT REFUSED: the car is rolling the other way"),
        3 => Some("SHIFT GIVEN UP: the speeds did not meet - neutral, try again"),
        4 => Some("REVERSE REFUSED: still rolling forward"),
        5 => Some("REVERSE REFUSED: the wheels are still turning"),
        _ => None,
    }
}

/// How long a refused change stays on the HUD [s].
const REFUSAL_SHOWN: f64 = 2.5;

/// The last refusal shown: the count of refusals it was the latest of and until when (app
/// time) it stays up.
#[derive(Default)]
struct RefusalShown {
    seen: Option<(u32, i32)>,
    until: f64,
}

impl RefusalShown {
    /// The refusal to show at `now` given the gearbox's count of refused changes and its
    /// last refusal: a new one for `REFUSAL_SHOWN` seconds.
    fn update(&mut self, now: f64, refusals: u32, code: i32) -> Option<&'static str> {
        let key = (refusals, code);
        if self.seen != Some(key) {
            // (Nothing at the start, on another car or after a reset: only a refusal
            // that happens while watching.)
            let fresh = self.seen.is_some_and(|(n, c)| refusals > n || (code != 0 && code != c));
            self.seen = Some(key);
            self.until = if fresh && code != 0 { now + REFUSAL_SHOWN } else { 0.0 };
        }
        if now < self.until {
            refusal_note(code)
        } else {
            None
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn update_control_hud(
    (ui, toasts): (Res<crate::control::ControlUi>, Res<crate::toasts::Toasts>),
    sim: Res<SimRes>,
    time: Res<Time>,
    rewind: Res<crate::replay::Rewind>,
    views: Views,
    // (Each view's own: the refusal its car's gearbox made. The wait for the ground is the
    // one simulation's.)
    mut refusal: Local<PerView<RefusalShown>>,
    mut held_since: Local<Option<f64>>,
    wheel: Res<crate::wheel::WheelState>,
    mut q_toast: Query<(&ViewId, &mut Node, &Children), (With<ToastText>, Without<McpText>)>,
    mut q_mcp: Query<(&mut Node, &Children), (With<McpText>, Without<ToastText>)>,
    mut q_text: Query<&mut Text>,
) {
    let _t = crate::bench::timer(crate::bench::Slot::Hud);
    for (view, mut node, children) in &mut q_toast {
        let Some(i) = views.car(*view) else { continue };
        let car = &sim.0.cars[i];
        // A physics fault stays on screen until the car is reset: in place (R, gamepad Back
        // as the help card calls Select), or back to the start for a car that has fallen
        // into the sea (reset in place would leave it on the seabed); the keys as bound now.
        let fault = car.fault_message().map(|f| {
            let keys = &wheel.keys;
            let here = keys.first(crate::controls::Function::Reset).unwrap_or("gamepad Back".into());
            match keys.first(crate::controls::Function::BackToStart) {
                Some(home) => format!("{f} - press {here} to reset here, {home} to go back to the start"),
                None => format!("{f} - press {here} to reset here"),
            }
        });
        // A gearbox without synchromesh: the change in progress. Every gearbox: a refused
        // change for a moment (live only: neither is recorded).
        let gb = car.car.gearbox();
        let refused = refusal.of(*view).update(
            time.elapsed_secs_f64(),
            gb.refusals,
            car.car.telemetry().shift_refusal,
        );
        let live = rewind.shown_of(i).is_none();
        let shift = if live { shift_note(&car.car) } else { None };
        let refused = if live { refused } else { None };
        // The world scene holding for its ground: why, when an object could not be read; a
        // wait of more than a second, said too.
        let now = time.elapsed_secs_f64();
        *held_since = sim.0.world_hold.then(|| held_since.unwrap_or(now));
        let held = sim
            .0
            .world_note
            .clone()
            .filter(|_| sim.0.world_hold)
            .or_else(|| {
                held_since
                    .filter(|t| now - t > 1.0)
                    .map(|_| "reading the ground round the car...".to_string())
            })
            .or_else(|| {
                // (a place asked for that has no ground, for a few seconds)
                sim.0
                    .world_said
                    .as_ref()
                    .filter(|(_, t)| t.elapsed().as_secs_f64() < 8.0)
                    .map(|(m, _)| m.clone())
            });
        node.display = if toasts.shown.is_empty()
            && fault.is_none()
            && shift.is_none()
            && refused.is_none()
            && held.is_none()
        {
            Display::None
        } else {
            Display::Flex
        };
        let msg = fault
            .as_deref()
            .into_iter()
            .chain(held.as_deref())
            .chain(refused)
            .chain(shift.as_deref())
            .chain(toasts.shown.iter().map(|(m, _)| m.as_str()))
            .collect::<Vec<_>>()
            .join("\n");
        for c in children.iter() {
            if let Ok(mut t) = q_text.get_mut(c) {
                if t.0 != msg {
                    t.0 = msg.clone();
                }
            }
        }
    }
    // The badge names who is connected: an MCP client, a tuning page, or both.
    let badge = match (ui.clients > 0, ui.web_clients > 0) {
        (true, true) => "MCP + WEB",
        (true, false) => "MCP",
        (false, true) => "WEB",
        (false, false) => "",
    };
    for (mut node, children) in &mut q_mcp {
        node.display = if badge.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
        for c in children.iter() {
            if let Ok(mut t) = q_text.get_mut(c) {
                if !badge.is_empty() && t.0 != badge {
                    t.0 = badge.to_string();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A gap stays between a dial's numbers whatever its scale, and a step that leaves one is kept: the speedometers and rev counters
    /// of the game's cars are numbered as their files say.
    #[test]
    fn a_dial_has_the_numbers_that_fit() {
        let speed = |v: f32| format!("{v:.0}");
        for k in crate::cars::CarKind::ALL {
            let d = k.dials();
            let steps = (d.speedo_major / 4.0, d.speedo_major);
            assert_eq!(steps_that_fit(d.speedo_max, d.speedo_major / 4.0, d.speedo_major, &speed), steps, "{k:?}");
            assert_eq!(steps_that_fit(d.tacho_max, 500.0, 1000.0, &|v| speed(v / 1000.0)), (500.0, 1000.0), "{k:?}");
        }
        for (max, step) in [(200.0, 20.0), (250.0, 25.0), (240.0, 40.0)] {
            assert_eq!(steps_that_fit(max, step / 4.0, step, &speed), (step / 4.0, step), "to {max}");
        }
        for (max, asked, step) in [(240.0, 20.0, 40.0), (300.0, 20.0, 50.0), (260.0, 20.0, 40.0), (320.0, 20.0, 40.0), (400.0, 20.0, 40.0), (400.0, 10.0, 40.0), (90.0, 2.0, 10.0), (45.0, 2.0, 5.0)] {
            let (marks, given) = steps_that_fit(max, asked / 4.0, asked, &speed);
            println!("to {max} by {asked}: numbers every {given}, marks every {marks}");
            assert_eq!(given, step, "to {max} by {asked}");
        }
        assert_eq!(steps_that_fit(22500.0, 500.0, 1000.0, &|v| speed(v / 1000.0)).1, 2000.0);
        // A scale's end far from its step (another file's), as the longest a file may name and beyond.
        for (max, asked) in [(800.0, 20.0), (9000.0, 20.0)] {
            let (marks, given) = steps_that_fit(max, asked / 4.0, asked, &speed);
            assert!(max / given <= 12.0 && max / marks <= 60.0, "to {max}: {given} {marks}");
        }
    }

    /// The top bar's lines are dark by day, and light on a dark ground once the sun is down.
    #[test]
    fn the_top_bar_is_light_at_night() {
        use bevy::ecs::system::RunSystemOnce;
        let mut w = World::new();
        let line = w.spawn((TextColor(INK), BoxShadow::default(), StatusText)).id();
        for (sun_deg, ink, ground) in [(40.0, INK, 0), (-1.9, INK, 0), (-2.1, WHITE, 1), (-40.0, WHITE, 1), (5.0, INK, 0)] {
            w.insert_resource(crate::dusk::Dusk { sun_deg });
            w.run_system_once(ink_bar).unwrap();
            assert_eq!(w.get::<TextColor>(line).unwrap().0, ink, "{sun_deg}");
            assert_eq!(w.get::<BoxShadow>(line).unwrap().len(), ground, "{sun_deg}");
        }
    }

    #[test]
    fn slide_tag() {
        let d = |x: f32| x.to_radians();
        assert!(rear_sliding(d(8.0), 10.0));
        assert!(rear_sliding(d(-8.0), 10.0));
        assert!(!rear_sliding(d(6.0), 10.0));
        assert!(!rear_sliding(d(30.0), 4.0), "below 15 km/h");
        assert!(!rear_sliding(f32::NAN, 10.0));
    }

    /// The city car's gearbox on the HUD: nothing in gear; an assisted change shown from
    /// the lever to the dogs home, stage by stage, with the time; a change that would
    /// over-rev refused, the refusal up for a moment and then gone; by hand, the lever in
    /// neutral with the speeds to match. Never anything on a car with synchromesh.
    #[test]
    fn gearbox_without_synchromesh_shown() {
        use crate::cars::CarKind;
        use crate::controls::shaping::RawInput;
        use m7_physics::driveline::ShiftPhase;
        let mut sim = crate::sim::Sim::new();
        let go = RawInput {
            throttle: 1.0,
            direct_pedals: true,
            direct_steer: true,
            ..Default::default()
        };
        // (The roadster changing gear: no note.)
        for k in 0..3000 {
            if k == 2000 {
                sim.cars[0].queue_shift(true);
            }
            sim.tick(&go);
            assert_eq!(shift_note(&sim.cars[0].car), None);
        }
        sim.set_car(0, CarKind::Piera);
        while sim.cars[0].car.telemetry().rpm < 4000.0 {
            sim.tick(&go);
            assert_eq!(
                shift_note(&sim.cars[0].car),
                None,
                "in gear: nothing to say"
            );
        }
        sim.cars[0].queue_shift(true);
        let mut notes: Vec<String> = Vec::new();
        let mut ticks = 0;
        loop {
            sim.tick(&go);
            ticks += 1;
            match (
                sim.cars[0].car.gearbox().phase,
                shift_note(&sim.cars[0].car),
            ) {
                (ShiftPhase::Dog { .. }, Some(n)) => {
                    assert!(n.starts_with("SHIFT 1 > 2: "), "{n}");
                    let stage = n.split("  ").next().unwrap().to_string();
                    if notes.last() != Some(&stage) {
                        notes.push(stage);
                    }
                }
                (ShiftPhase::Dog { .. }, None) => panic!("a change in progress not shown"),
                _ if sim.cars[0].car.gearbox().gear == 2 => break,
                _ => {}
            }
            assert!(ticks < 6000, "the change did not finish");
        }
        let secs = ticks as f64 * crate::sim::DT;
        assert!((1.0..2.5).contains(&secs), "an assisted change up took {secs:.2} s");
        assert!(notes.len() >= 4, "stages shown: {notes:?}");
        assert!(notes[0].ends_with("clutch in") && notes[1].ends_with("revs falling"), "{notes:?}");
        // A second press while it works is ignored (the lever is busy).
        while sim.cars[0].car.telemetry().rpm < 3700.0 {
            sim.tick(&go);
        }
        // Down to first at this speed would over-rev: refused, shown, then gone.
        let mut shown = RefusalShown::default();
        let code = |s: &crate::sim::Sim| s.cars[0].car.telemetry().shift_refusal;
        assert_eq!(
            shown.update(0.0, sim.cars[0].car.gearbox().refusals, code(&sim)),
            None
        );
        sim.cars[0].queue_shift(false);
        for _ in 0..200 {
            sim.tick(&go);
        }
        assert_eq!((sim.cars[0].car.gearbox().gear, code(&sim)), (2, 1));
        let note = shown.update(10.0, sim.cars[0].car.gearbox().refusals, code(&sim));
        assert_eq!(note, refusal_note(1));
        assert!(note.unwrap().contains("over-rev"));
        assert_eq!(
            shown.update(
                10.0 + REFUSAL_SHOWN - 0.1,
                sim.cars[0].car.gearbox().refusals,
                code(&sim)
            ),
            note
        );
        assert_eq!(
            shown.update(
                10.0 + REFUSAL_SHOWN + 0.1,
                sim.cars[0].car.gearbox().refusals,
                code(&sim)
            ),
            None
        );
        // (A refusal already there when the HUD first looks is not news.)
        assert_eq!(
            RefusalShown::default().update(0.0, sim.cars[0].car.gearbox().refusals, code(&sim)),
            None
        );
        assert!(refusal_note(2).unwrap().contains("other way") && refusal_note(0).is_none());
        // By hand: a press takes the lever out of gear; the speeds are not matched, so
        // it comes to rest in neutral, and the HUD says what the gears either side need.
        sim.cars[0].set_shift_assist(false);
        sim.cars[0].queue_shift(true);
        let mut pushed = false;
        for _ in 0..1500 {
            sim.tick(&go);
            if let Some(n) = shift_note(&sim.cars[0].car) {
                pushed |= n.contains("pushing the lever");
            }
        }
        assert!(pushed, "the push was not shown");
        let n = shift_note(&sim.cars[0].car).expect("held in neutral");
        assert!(n.starts_with("NEUTRAL  gearbox input ") && n.contains("3 needs ") && n.contains("1 needs "), "{n}");
        assert!(matches!(sim.cars[0].car.gearbox().phase, ShiftPhase::NeutralHeld { from: 2 }));
        // As a keyboard or pad player does it (no clutch pedal: the clutch stays in while
        // the lever is in neutral): off the throttle until the gearbox input has fallen to
        // what third needs, then the lever again, and it goes in without a refusal.
        let lift = RawInput { throttle: 0.0, ..go };
        let needs = |sim: &crate::sim::Sim| {
            let t = sim.cars[0].car.telemetry();
            0.5 * (t.wheels[2].spin_speed + t.wheels[3].spin_speed)
                * sim.cars[0].car.params().driveline.overall_ratio(3).unwrap()
                * 60.0
                / std::f64::consts::TAU
        };
        let mut waited = 0;
        while sim.cars[0].car.telemetry().gearbox_input_rpm > needs(&sim) + 40.0 {
            sim.tick(&lift);
            waited += 1;
            assert!(
                waited < 8000,
                "the input never fell to third's speed ({:.0} rpm, needs {:.0})",
                sim.cars[0].car.telemetry().gearbox_input_rpm,
                needs(&sim)
            );
        }
        sim.cars[0].queue_shift(true);
        for _ in 0..1500 {
            sim.tick(&lift);
        }
        assert_eq!(
            sim.cars[0].car.gearbox().gear,
            3,
            "by hand, revs matched: {:?}",
            sim.cars[0].car.gearbox().phase
        );
        assert_eq!(shift_note(&sim.cars[0].car), None);
    }

    /// In a gearbox without synchromesh presses are dropped while a change is on, but not while the lever is pushed towards reverse: up
    /// takes it back to neutral, with nothing refused.
    #[test]
    fn a_press_up_ends_the_push_towards_reverse() {
        let mut sim = crate::sim::Sim::new();
        sim.set_car(0, crate::cars::CarKind::Piera);
        let none = crate::controls::shaping::RawInput::default();
        let ticks = |sim: &mut crate::sim::Sim, n: usize| (0..n).for_each(|_| sim.tick(&none));
        sim.cars[0].queue_shift(true);
        ticks(&mut sim, 50);
        sim.cars[0].queue_shift(true);
        ticks(&mut sim, 50);
        assert_eq!(sim.cars[0].car.gearbox().target, 2, "a press in a change up is dropped");
        sim.cars[0].car.reset(m7_physics::nalgebra::Vector3::zeros(), 0.0);
        sim.cars[0].car.shift_neutral();
        sim.cars[0].car.set_motion(m7_physics::nalgebra::Vector3::new(8.0, 0.0, 0.0), m7_physics::nalgebra::Vector3::zeros());
        let refusals = sim.cars[0].car.gearbox().refusals;
        sim.cars[0].queue_shift(false);
        sim.cars[0].queue_shift(false);
        ticks(&mut sim, 100);
        assert_eq!(sim.cars[0].car.gearbox().target, -1);
        sim.cars[0].queue_shift(true);
        ticks(&mut sim, 600);
        let gb = sim.cars[0].car.gearbox();
        assert_eq!((gb.gear, gb.target, gb.refusals), (0, 0, refusals));
    }

    /// One shift too many while the car rolls: it stays in neutral and the HUD says why, for every car.
    #[test]
    fn a_refused_reverse_is_said() {
        let v3 = m7_physics::nalgebra::Vector3::new;
        for kind in crate::cars::CarKind::all() {
            let mut sim = crate::sim::Sim::new();
            sim.set_car(0, kind);
            sim.cars[0].car.shift_neutral();
            sim.cars[0].car.set_motion(v3(47.0 / 3.6, 0.0, 0.0), v3(0.0, 0.0, 0.0));
            let mut shown = RefusalShown::default();
            let mut note = |sim: &crate::sim::Sim, now: f64| {
                shown.update(now, sim.cars[0].car.gearbox().refusals, sim.cars[0].car.telemetry().shift_refusal)
            };
            assert_eq!(note(&sim, 0.0), None);
            let mut said = None;
            for i in 0..2400 {
                // (twice: la Piera's lever remembers the gear it came from)
                if i % 800 == 0 && said.is_none() {
                    sim.cars[0].queue_shift(false);
                }
                sim.tick(&crate::controls::shaping::RawInput::default());
                assert!(sim.cars[0].car.gear() >= 0, "{}", kind.label());
                said = said.or(note(&sim, 1.0));
            }
            assert_eq!(said, refusal_note(4), "{}", kind.label());
        }
    }

    #[test]
    fn replay_tag_text() {
        assert_eq!(replay_tag(-12.34, 0.5, true), "REPLAY  -12.3 s  0.5x");
        assert_eq!(replay_tag(0.0, 1.0, false), "REPLAY  0.0 s  1x  paused");
        assert_eq!(replay_tag(-2.0, 0.25, true), "REPLAY  -2.0 s  0.25x");
    }

    #[test]
    fn status_line_input_on_the_pc_is_the_device() {
        for a in ["keyboard", "pad", "touch", "wheel (G29)"] {
            for overlay in [false, true] {
                assert_eq!(input_label(a, false, overlay), a);
            }
        }
    }

    #[test]
    fn rate_line_keeps_its_width_and_holds() {
        assert_eq!(rate_line(96.4, 999.6), "  96 fps | physics 1000 Hz");
        assert_eq!(rate_line(212.0, 999.4).len(), rate_line(9.0, 1001.0).len());
        let mut r = RateShown::default();
        assert_eq!(r.line(0.0, 100.0, 1000.0), " 100 fps | physics 1000 Hz");
        assert_eq!(r.line(0.3, 120.0, 999.0), " 100 fps | physics 1000 Hz", "held");
        assert_eq!(r.line(0.6, 120.0, 999.0), " 120 fps | physics  999 Hz");
    }

    #[test]
    fn status_line_input_on_the_touch_layer_names_the_source() {
        // (gather_input's word, the overlay shows) -> label
        assert_eq!(input_label("touch", true, true), "touch");
        assert_eq!(input_label("touch", true, false), "touch");
        assert_eq!(input_label("keyboard", true, true), "touch", "nothing attached");
        assert_eq!(input_label("pad", true, true), "touch", "a finger came last");
        assert_eq!(input_label("pad", true, false), "controller");
        assert_eq!(input_label("keyboard", true, false), "keyboard");
        assert_eq!(input_label("wheel (G29)", true, true), "wheel (G29)");
    }

    /// The status line of car `kind` as it starts, on the PC with the default keys and the
    /// keyboard, aids on, nothing changed (`touch`: on the touch layer).
    fn usual(kind: crate::cars::CarKind, touch: bool) -> String {
        let mut sim = crate::sim::Sim::new();
        sim.set_car(0, kind);
        let keys = crate::controls::keymap::KeyMap::default();
        let key = |a| keys.hint(a);
        status_line(&Status {
            input: if touch { "touch" } else { "keyboard" }.into(),
            aids: Some(true),
            ..car_status(&sim.cars[0], &key, touch)
        })
    }

    #[test]
    fn status_line_of_every_car_names_it_and_its_engine() {
        for k in crate::cars::CarKind::ALL {
            let sim = {
                let mut s = crate::sim::Sim::new();
                s.set_car(0, k);
                s
            };
            let line = usual(k, false);
            let parts: Vec<&str> = line.split(" | ").collect();
            assert_eq!(parts[0], k.label(), "{line}");
            assert!(parts[1].starts_with(&sim.cars[0].car.params().engine.name), "{line}");
            assert_eq!(k.engine_swap(), parts[1].ends_with(')'), "engine key only with a swap: {line}");
            assert!(!line.contains("| 4x4 "), "the lamp shows it: {line}");
            let lever = crate::transfer_lever::status_word(&sim.cars[0]);
            assert_eq!(k.has_transfer(), lever.is_some());
            assert!(lever.is_none_or(|w| usual(k, true).contains(&format!("| {w} |"))), "{lever:?}");
            // (on the PC the aids are the dash's lamp)
            assert!(line.ends_with("| keyboard | H help"), "{line}");
            for o in k.options() {
                if let Some(w) = o.does.status_word() {
                    assert!(line.contains(&format!("| {w} ")), "{w} missing: {line}");
                }
            }
            assert!(!line.contains("cam") && !line.contains("flex") && !line.contains("body"), "{line}");
            assert!(line.is_ascii(), "{line}");
        }
    }

    #[test]
    fn status_line_on_the_touch_layer_has_no_keys() {
        for k in crate::cars::CarKind::ALL {
            let line = usual(k, true);
            assert!(!line.contains('('), "no key hints: {line}");
            assert!(!line.contains("H help"), "{line}");
            assert!(line.ends_with("| touch | aids ON"), "{line}");
        }
    }

    #[test]
    fn status_line_items_per_state() {
        let base = Status {
            car: "la Scheggia",
            engine: "1.6 sixteen-valve".into(),
            engine_key: String::new(),
            options: vec![],
            transfer: None,
            input: "keyboard".into(),
            aids: Some(true),
            changed: vec![],
            paused: false,
            contact: false,
            scrape: false,
            slide: false,
            touch: false,
        };
        // On the PC the dash's lamp shows the aids; on the touch layer the line names them.
        assert_eq!(status_line(&base), "la Scheggia | 1.6 sixteen-valve | keyboard | H help");
        let off = Status { aids: Some(false), touch: true, ..base.clone() };
        assert!(status_line(&off).ends_with("| aids OFF"));
        // A wheel has no aids: the item is left out.
        let wheel = Status { input: "wheel (G29) FFB on".into(), aids: None, ..base.clone() };
        assert_eq!(status_line(&wheel), "la Scheggia | 1.6 sixteen-valve | wheel (G29) FFB on | H help");
        let four = Status { transfer: Some("4x4 in"), ..base.clone() };
        assert!(!status_line(&four).contains("4x4"), "the dash's lamp shows it");
        let four = Status { transfer: Some("4x4 out"), touch: true, ..base.clone() };
        assert!(status_line(&four).contains("| 4x4 out |"));
        let opts = Status {
            options: vec![("tyres", "slick".into(), String::new()), ("roof", "open".into(), " (X)".into())],
            ..base.clone()
        };
        assert!(status_line(&opts).contains("| tyres slick | roof open (X) |"));
        let changed = Status { changed: vec!["3 setup values".into(), "body translucent".into()], ..base.clone() };
        assert!(status_line(&changed).contains("| changed: 3 setup values, body translucent |"));
        // The warnings in a fixed order, before the help key.
        let all = Status { paused: true, contact: true, scrape: true, slide: true, ..base.clone() };
        assert!(status_line(&all).ends_with("| PAUSED | CONTACT | SCRAPE | SLIDE | H help"));
    }

    #[test]
    fn changed_items_name_what_is_not_default() {
        use crate::car_view::BodyMode;
        let solid = BodyMode::default();
        assert!(changed_items(0, solid, false).is_empty());
        assert_eq!(changed_items(1, solid, false), ["1 setup value"]);
        assert_eq!(changed_items(4, solid, false), ["4 setup values"]);
        let frame = changed_items(0, BodyMode::FrameOnly, false);
        assert_eq!(frame, [format!("body {}", BodyMode::FrameOnly.label())]);
        // The touch layer has no control for the body view.
        assert!(changed_items(0, BodyMode::FrameOnly, true).is_empty());
    }

    #[test]
    fn scene_labels() {
        let w = |source, stale| scene_label("world", source, stale, "v12");
        assert_eq!(w(WorldSource::Online, false), "world | online | format v12 (scene bricks)");
        assert_eq!(w(WorldSource::Online, true), "world | offline: cached copy | format v12 (scene bricks)");
        assert_eq!(w(WorldSource::Folder, false), "world | from a folder | format v12 (scene bricks)");
        assert_eq!(w(WorldSource::Zip, false), "world | from a zip | format v12 (scene bricks)");
    }

    /// Lines of `text` word-wrapped greedily at `chars` characters (as the HUD's text wraps
    /// at the window's edge).
    fn wrapped_lines(text: &str, chars: usize) -> usize {
        let (mut lines, mut len) = (1, 0);
        for w in text.split(' ') {
            let add = if len == 0 { w.len() } else { len + 1 + w.len() };
            if add > chars && len > 0 {
                lines += 1;
                len = w.len();
            } else {
                len = add;
            }
        }
        lines
    }

    /// Characters across a window `w` px wide: the line's 12 px margins, FiraMono at 14 px
    /// (8.4 px a character, measured from a picture).
    fn across(w: f32) -> usize {
        ((w - 24.0) / 8.4) as usize
    }

    #[test]
    fn status_line_fits_one_line_at_1280_for_every_car() {
        for k in crate::cars::CarKind::ALL {
            let line = usual(k, false);
            assert_eq!(wrapped_lines(&line, across(1280.0)), 1, "{} chars: {line}", line.len());
        }
    }

    #[test]
    fn the_busiest_status_line_wraps_to_few_lines() {
        // Every item at once, the longest car's options, a wheel's name and all warnings.
        for k in crate::cars::CarKind::ALL {
            let mut sim = crate::sim::Sim::new();
            sim.set_car(0, k);
            let keys = crate::controls::keymap::KeyMap::default();
            let key = |a| keys.hint(a);
            let line = status_line(&Status {
                input: "wheel (Logitech G923 Racing Wheel) FFB on".into(),
                aids: Some(false),
                changed: vec!["12 setup values".into(), "body translucent".into()],
                paused: true,
                contact: true,
                scrape: true,
                slide: true,
                ..car_status(&sim.cars[0], &key, false)
            });
            assert!(wrapped_lines(&line, across(1280.0)) <= 2, "{line}");
            assert!(wrapped_lines(&line, across(800.0)) <= 3, "{line}");
        }
    }

    #[test]
    fn replay_tag_hidden_under_the_help_pause_only() {
        assert!(replay_tag_shows(true, false));
        assert!(
            !replay_tag_shows(true, true),
            "the help or menu paused, no replay asked for"
        );
        assert!(!replay_tag_shows(false, false));
    }

    /// The car's arrow: its tip up, its notch at the back clear, gold inside a dark line.
    #[test]
    fn the_map_s_arrow_points_up() {
        let img = super::arrow_image();
        let d = img.data.as_ref().unwrap();
        let px = |x: usize, y: usize| &d[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        let gold = |p: &[u8]| p[0] > 190 && p[2] < 100 && p[3] == 255;
        let dark = |p: &[u8]| p[0] < 30 && p[3] > 100;
        assert!(dark(px(32, 4)) && gold(px(32, 24)), "the tip");
        assert_eq!(px(32, 56)[3], 0, "the notch");
        assert!(px(12, 58)[3] > 0 && px(51, 58)[3] > 0, "the back's corners");
        assert_eq!((px(12, 8)[3], px(51, 8)[3]), (0, 0), "narrow in front");
    }

    /// Two players' HUDs: in each the frame and the picture of that player's own map, a
    /// quarter of the view's height within its bounds.
    #[test]
    fn each_hud_shows_its_player_s_map() {
        use crate::views::{FrameOf, PictureOf, ViewId};
        use bevy::ecs::system::RunSystemOnce;
        use bevy::prelude::*;
        let mut w = World::new();
        w.init_resource::<Assets<Image>>();
        w.run_system_once(|mut c: Commands, mut images: ResMut<Assets<Image>>| {
            for k in 0..2 {
                c.spawn((crate::camera::HudCamera, ViewId(k)));
                let profile = crate::views::Profile {
                    light: crate::views::Light::Flat,
                    place: crate::views::Place::Picture { rate: None },
                };
                let of = (ViewId(k), default());
                crate::views::spawn_view(&mut c, &mut images, of, profile)
                    .1
                    .insert(crate::minimap::MinimapMode::default());
            }
        })
        .unwrap();
        w.run_system_once(super::spawn_hud).unwrap();
        let mut frames = w.query::<(Entity, &FrameOf, &Node)>();
        let frames: Vec<_> = frames.iter(&w).map(|(e, f, n)| (e, f.0, n.clone())).collect();
        assert_eq!(frames.len(), 2);
        for (e, map, node) in frames {
            for (side, min, max) in [
                (node.width, node.min_width, node.max_width),
                (node.height, node.min_height, node.max_height),
            ] {
                assert_eq!((side, min, max), (vh(25), px(120), px(240)));
            }
            let picture = w.get::<Children>(e).unwrap()[0];
            assert_eq!(w.get::<PictureOf>(picture).unwrap().0, map);
            let mut root = e;
            while let Some(up) = w.get::<ChildOf>(root) {
                root = up.parent();
            }
            let hud = w.get::<UiTargetCamera>(root).unwrap().entity();
            assert_eq!(w.get::<ViewId>(hud), w.get::<ViewId>(map));
        }
    }
}

/// Latin letters without their accents (the HUD font is ASCII only); other characters
/// become '-'.
pub(crate) fn ascii(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'à' | 'á' | 'â' => 'a',
            'è' | 'é' | 'ê' => 'e',
            'ì' | 'í' | 'î' => 'i',
            'ò' | 'ó' | 'ô' => 'o',
            'ù' | 'ú' | 'û' => 'u',
            'À' | 'Á' => 'A',
            'È' | 'É' => 'E',
            'Ì' | 'Í' => 'I',
            'Ò' | 'Ó' => 'O',
            'Ù' | 'Ú' => 'U',
            c if c.is_ascii() => c,
            _ => '-',
        })
        .collect()
}
