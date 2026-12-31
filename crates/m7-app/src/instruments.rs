//! The HUD's bottom-right pair of dials, drawn as the speedometer and the rev counter are
//! (black face, light rim, white figures, orange pointers): a clock with the sky's time and
//! date (`sky_clock`), set in place with the mouse, and an inclinometer, a ball whose
//! horizon shows the car's pitch and roll.
//!
//! The clock: drag on its face to turn the hands (a turn is 12 hours, in the sky's
//! 5-minute steps; past midnight the date moves with them), the wheel over the face moves
//! 5 minutes a notch; click the date's left or right half, or the wheel over it, for a day
//! back or on; right-click goes back to the computer's clock and date. The pointer over it
//! lights its rim (and the date, over the date), changes the cursor (`dash::hud_cursor`) and shows what it does in a line above it; while
//! the hands turn, that line shows the date and time set. It is Rome time, as the sky's. Not in builds with the painted sky only (the
//! browser and the iPad), where the time has nothing to move.
//!
//! The inclinometer shows the body's attitude against the true vertical (the chassis pose),
//! as a gyro horizon does: a ball or pendulum instrument settles on the apparent gravity
//! instead, and so leans with the car's acceleration in a corner or under braking. Assumed, not taken from any instrument: the ball's
//! scale of 1.2 px per degree of pitch, the 45-degree ends of both scales.

use crate::hud::{gauge_face, ring_mark, text, DIAL, DIM, FACE, NEEDLE, WHITE};
use crate::sky_clock::{now_unix, SkyClock, SHIFT_STEP_MIN};
use crate::views::{in_view, under, HudCams, Picture, ViewId, Views};
use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use bevy::ui::UiGlobalTransform;

pub struct InstrumentsPlugin;

impl Plugin for InstrumentsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ClockPointer>()
            .add_systems(Update, clock_input.before(crate::Stage::Camera))
            .add_systems(
                Update,
                (update_clock, update_incline, turn_compass, show_hover).in_set(crate::Stage::Hud),
            );
    }
}

/// The face's inside radius [px] (the rim is 3 px).
const R: f32 = (DIAL - 6.0) * 0.5;
/// The hint's width over the clock [px].
const HINT_W: f32 = 280.0;
/// The hint's gap above the clock's face, its text and the padding above and below [px].
const HINT_GAP: f32 = 16.0;
const HINT_TEXT: f32 = 12.0;
const HINT_PAD: f32 = 4.0;
/// How far above the clock's face a one-line hint ends [px] (a text line is 1.2 of its
/// size: Bevy's default, assumed as in `hud`).
pub(crate) fn hint_rise() -> f32 {
    HINT_GAP + HINT_TEXT * 1.2 + 2.0 * HINT_PAD
}
/// The rim's colour under the pointer.
const RIM_LIT: Color = Color::srgb(1.0, 0.72, 0.35);
/// The inclinometer ball's radius [px].
const BALL_R: f32 = 62.0;
/// The ball's pitch scale [px per degree] (an estimate: 40 degrees reach near its edge).
const PX_PER_DEG: f32 = 1.2;
/// The ends of the pitch and roll scales [deg].
const SCALE_END_DEG: f32 = 45.0;
/// The ball's upper and lower halves.
const SKY: Color = Color::srgb(0.13, 0.19, 0.27);
const GROUND: Color = Color::srgb(0.17, 0.13, 0.10);

#[derive(Component)]
struct ClockFace;
/// A round black button at a corner of the clock's square: NOW, or a knob for the
/// hour, the day or the month (the wheel over it, or a drag up or down, steps it).
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClockKey {
    Now,
    Hour,
    Day,
    Month,
}

impl ClockKey {
    /// Clockwise from the top left: H, D, M, NOW.
    pub const ALL: [ClockKey; 4] = [ClockKey::Hour, ClockKey::Day, ClockKey::Month, ClockKey::Now];

    fn label(self) -> &'static str {
        match self {
            ClockKey::Now => "NOW",
            ClockKey::Hour => "H",
            ClockKey::Day => "D",
            ClockKey::Month => "M",
        }
    }
}

/// The corner buttons' diameter [px].
const KEY: f32 = 28.0;
/// A drag over a knob steps it once every this many pixels [px].
const KEY_DRAG_PX: f32 = 16.0;

/// The line above the clock that says what the pointer can do there (hidden off it).
#[derive(Component)]
struct ClockHint;
#[derive(Component)]
struct HourHand;
#[derive(Component)]
struct MinuteHand;
#[derive(Component)]
struct SecondHand;
/// The date above the hub ("21 DEC"); its two halves step the day.
#[derive(Component)]
struct DateText;
#[derive(Component)]
struct YearText;
/// The ball's turn (roll).
#[derive(Component)]
struct BallRoll;
/// The ball's strip, moved up and down (pitch).
#[derive(Component)]
struct BallPitch;
/// The roll marks on the bezel, turned with the horizon.
#[derive(Component)]
struct RollMarks;

/// Both dials of `view`, in the panel `p`; the clock only where the real sky is drawn
/// (`sky::supported`).
pub fn spawn(p: &mut ChildSpawnerCommands, ball_mask: &Handle<Image>, view: ViewId) {
    if crate::sky::supported() {
        spawn_clock(p, view);
    }
    spawn_incline(p, ball_mask, view);
}

/// A hand from the hub: `len` towards the turned end, `tail` behind the hub, in a
/// face-sized node turned by its `UiTransform` (clockwise from 12).
fn hand(
    d: &mut ChildSpawnerCommands,
    len: f32,
    tail: f32,
    width: f32,
    colour: Color,
    marker: impl Component,
) {
    d.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            top: px(0),
            width: percent(100),
            height: percent(100),
            ..default()
        },
        UiTransform::default(),
        marker,
    ))
    .with_children(|h| {
        h.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(R - width * 0.5),
                top: px(R - len),
                width: px(width),
                height: px(len + tail),
                border_radius: BorderRadius::all(px(width * 0.5)),
                ..default()
            },
            BackgroundColor(colour),
        ));
    });
}

fn spawn_clock(p: &mut ChildSpawnerCommands, view: ViewId) {
    let mut face = gauge_face(p);
    face.insert((ClockFace, view));
    face.with_children(|d| {
        // The corner buttons, one in each corner of the dial's square, all alike.
        for (i, k) in ClockKey::ALL.into_iter().enumerate() {
            let (bottom, left) = (i >= 2, i == 0 || i == 3);
            let edge = px(-3);
            d.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: if left { edge } else { Val::Auto },
                    right: if left { Val::Auto } else { edge },
                    top: if bottom { Val::Auto } else { edge },
                    bottom: if bottom { edge } else { Val::Auto },
                    width: px(KEY),
                    height: px(KEY),
                    border: UiRect::all(px(2)),
                    border_radius: BorderRadius::MAX,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(FACE),
                BorderColor::all(crate::hud::RIM),
                k,
                view,
            ))
            .with_children(|b| {
                let size = if k == ClockKey::Now { 9.0 } else { 13.0 };
                b.spawn(text(k.label(), size, WHITE));
            });
        }
        // The hint, centred over the face and clear of the panel's top.
        d.spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: percent(100),
                left: px(R - HINT_W * 0.5),
                width: px(HINT_W),
                margin: UiRect::bottom(px(HINT_GAP)),
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
            ClockHint,
            view,
        ))
        .with_children(|h| {
            h.spawn((
                Node {
                    padding: UiRect::axes(px(8), px(HINT_PAD)),
                    border_radius: BorderRadius::all(px(6)),
                    ..default()
                },
                BackgroundColor(crate::hud::PANEL),
            ))
            .with_children(|b| {
                b.spawn((text("", HINT_TEXT, WHITE), TextLayout::justify(Justify::Center)));
            });
        });
        // The minute track: 60 marks, the hours longer.
        for k in 0..60 {
            let hour = k % 5 == 0;
            ring_mark(
                d,
                90.0 + 6.0 * k as f32,
                if hour { R - 12.0 } else { R - 7.0 },
                R - 2.0,
                if hour { 3.0 } else { 1.5 },
                WHITE,
            );
        }
        // The twelve hours.
        for h in 1..=12 {
            let label = h.to_string();
            let a = (90.0 + 30.0 * h as f32).to_radians();
            let (x, y) = (R - 62.0 * a.cos(), R - 62.0 * a.sin());
            let w = 8.4 * label.len() as f32;
            d.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(x - w * 0.5),
                    top: px(y - 9.0),
                    ..default()
                },
                text(&label, 14.0, WHITE),
            ));
        }
        // The date above the hub, where the other dials have their unit, and the year
        // under it, where they have their figures.
        for (top, size, colour, year) in [(50.0, 13.0, WHITE, false), (108.0, 11.0, DIM, true)] {
            d.spawn(Node {
                position_type: PositionType::Absolute,
                top: px(top),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|t| {
                let mut e = t.spawn(text("", size, colour));
                if year {
                    e.insert(YearText);
                } else {
                    e.insert((DateText, view));
                }
            });
        }
        hand(d, 42.0, 10.0, 5.0, WHITE, HourHand);
        hand(d, 66.0, 12.0, 3.0, WHITE, MinuteHand);
        hand(d, 72.0, 18.0, 1.5, NEEDLE, SecondHand);
        // The hub.
        d.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(R - 5.0),
                top: px(R - 5.0),
                width: px(10),
                height: px(10),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(NEEDLE),
        ));
    });
}

fn spawn_incline(p: &mut ChildSpawnerCommands, ball_mask: &Handle<Image>, view: ViewId) {
    let mut face = gauge_face(p);
    face.with_children(|d| {
        // The ball, clipped to its square; the mask rounds it.
        d.spawn(Node {
            position_type: PositionType::Absolute,
            left: px(R - BALL_R),
            top: px(R - BALL_R),
            width: px(2.0 * BALL_R),
            height: px(2.0 * BALL_R),
            overflow: Overflow::clip(),
            ..default()
        })
        .with_children(|b| {
            let side = 4.0 * BALL_R;
            b.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(BALL_R - side * 0.5),
                    top: px(BALL_R - side * 0.5),
                    width: px(side),
                    height: px(side),
                    ..default()
                },
                UiTransform::default(),
                BallRoll,
                view,
            ))
            .with_children(|r| spawn_ball_strip(r, side, view));
        });
        d.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: px(2.0 * R),
                height: px(2.0 * R),
                ..default()
            },
            ImageNode::new(ball_mask.clone()),
        ));
        // The roll scale on the bezel, at 9 and 3 o'clock: every 5 degrees, longer every 10.
        let mut a = -SCALE_END_DEG;
        while a <= SCALE_END_DEG + 0.1 {
            let major = (a / 10.0).round() * 10.0 == a;
            for base in [0.0, 180.0] {
                ring_mark(
                    d,
                    base + a,
                    BALL_R + 2.0,
                    BALL_R + if major { 11.0 } else { 7.0 },
                    if major { 2.5 } else { 1.5 },
                    WHITE,
                );
            }
            a += 5.0;
        }
        // Its figures, outside the marks.
        for v in [20.0_f32, 40.0] {
            for base in [0.0_f32, 180.0] {
                for sign in [-1.0_f32, 1.0] {
                    let ang = (base + sign * v).to_radians();
                    let r = BALL_R + 18.0;
                    let (x, y) = (R - r * ang.cos(), R - r * ang.sin());
                    d.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(x - 7.0),
                            top: px(y - 6.0),
                            ..default()
                        },
                        text(&format!("{v:.0}"), 10.0, DIM),
                    ));
                }
            }
        }
        // The roll marks, the horizon's two ends on the bezel.
        d.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100),
                height: percent(100),
                ..default()
            },
            UiTransform::default(),
            RollMarks,
            view,
        ))
        .with_children(|m| {
            ring_mark(m, 0.0, BALL_R - 4.0, BALL_R + 9.0, 3.0, NEEDLE);
            ring_mark(m, 180.0, BALL_R - 4.0, BALL_R + 9.0, 3.0, NEEDLE);
        });
        // The fixed index: two short arms and a dot.
        for (left, w) in [(R - 30.0, 20.0), (R + 10.0, 20.0)] {
            d.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(left),
                    top: px(R - 1.5),
                    width: px(w),
                    height: px(3),
                    ..default()
                },
                BackgroundColor(NEEDLE),
            ));
        }
        d.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(R - 3.0),
                top: px(R - 3.0),
                width: px(6),
                height: px(6),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(NEEDLE),
        ));
    });
}

/// The ball's face: the upper and lower halves, the horizon and the pitch ladder (every
/// 10 degrees, figured at 20 and 40), in a strip as wide as the turned square.
fn spawn_ball_strip(r: &mut ChildSpawnerCommands, side: f32, view: ViewId) {
    let h = 2.0 * (BALL_R + SCALE_END_DEG * PX_PER_DEG) + 8.0;
    let mid = h * 0.5;
    r.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            top: px(side * 0.5 - mid),
            width: percent(100),
            height: px(h),
            ..default()
        },
        BallPitch,
        view,
    ))
    .with_children(|s| {
        for (top, colour) in [(0.0, SKY), (mid, GROUND)] {
            s.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0),
                    top: px(top),
                    width: percent(100),
                    height: px(mid),
                    ..default()
                },
                BackgroundColor(colour),
            ));
        }
        s.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(mid - 1.0),
                width: percent(100),
                height: px(2),
                ..default()
            },
            BackgroundColor(WHITE),
        ));
        for deg in [10.0_f32, 20.0, 30.0, 40.0] {
            let w = if deg % 20.0 == 0.0 { 36.0 } else { 20.0 };
            for sign in [-1.0_f32, 1.0] {
                let y = mid + sign * deg * PX_PER_DEG;
                s.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(side * 0.5 - w * 0.5),
                        top: px(y - 0.75),
                        width: px(w),
                        height: px(1.5),
                        ..default()
                    },
                    BackgroundColor(WHITE),
                ));
                if deg % 20.0 == 0.0 {
                    s.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(side * 0.5 + w * 0.5 + 3.0),
                            top: px(y - 6.0),
                            ..default()
                        },
                        text(&format!("{deg:.0}"), 9.0, WHITE),
                    ));
                }
            }
        }
    });
}

/// The ball's mask: the face's colour from the ball's edge out to the face's, clear inside
/// and outside (smoothed over a pixel), so the square ball shows round.
pub fn ball_mask_image() -> Image {
    let n = (2.0 * R) as usize;
    let c = FACE.to_srgba();
    let rgb = [c.red, c.green, c.blue].map(|v| (v * 255.0).round() as u8);
    let mut data = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (x as f32 + 0.5 - R, y as f32 + 0.5 - R);
            let d = (dx * dx + dy * dy).sqrt();
            let a = ((d - BALL_R + 0.5).clamp(0.0, 1.0)) * ((R + 0.5 - d).clamp(0.0, 1.0));
            let i = (y * n + x) * 4;
            data[i..i + 3].copy_from_slice(&rgb);
            data[i + 3] = (a * 255.0).round() as u8;
        }
    }
    square_image(n, data)
}

/// A picture `n` pixels square of the colour `at` gives each point (x right, y up, both
/// -1..1; `None`: clear), its edges smoothed (4 x 4 samples a pixel).
pub fn smooth_image(n: usize, at: impl Fn(f32, f32) -> Option<[f32; 3]>) -> Image {
    const SUB: usize = 4;
    let place =
        |k: usize, sub: usize| ((k * SUB + sub) as f32 + 0.5) / (n * SUB) as f32 * 2.0 - 1.0;
    let mut data = Vec::with_capacity(n * n * 4);
    for k in 0..n * n {
        let hits: Vec<Vec3> = (0..SUB * SUB)
            .filter_map(|s| at(place(k % n, s % SUB), -place(k / n, s / SUB)))
            .map(Vec3::from_array)
            .collect();
        // (straight colour, the coverage as alpha)
        let colour = hits.iter().sum::<Vec3>() / hits.len().max(1) as f32;
        let pixel = colour.extend(hits.len() as f32 / (SUB * SUB) as f32);
        data.extend(pixel.to_array().map(|v| (v * 255.0).round() as u8));
    }
    square_image(n, data)
}

/// `data` (sRGB and alpha, a byte each) as a picture `n` pixels square.
fn square_image(n: usize, data: Vec<u8>) -> Image {
    Image::new(
        bevy::render::render_resource::Extent3d {
            width: n as u32,
            height: n as u32,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        data,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    )
}

/// The compass's needle: a narrow diamond, its upper half red and its lower half white.
pub fn needle_image() -> Image {
    smooth_image(64, |x, y| {
        let inside = x.abs() / 0.30 + y.abs() / 0.86 <= 1.0;
        inside.then_some(if y >= 0.0 {
            [0.86, 0.12, 0.10]
        } else {
            [0.95, 0.95, 0.95]
        })
    })
}

/// The compass's needle over the picture of this view.
#[derive(Component)]
struct Compass(Entity);

/// The compass's disc across [px].
const COMPASS: f32 = 30.0;

/// A compass in the bottom right corner of the node that shows the picture of the view
/// `map`.
pub fn spawn_compass(p: &mut ChildSpawnerCommands, map: Entity, needle: &Handle<Image>) {
    p.spawn((
        Node {
            position_type: PositionType::Absolute,
            right: px(6),
            bottom: px(6),
            width: px(COMPASS),
            height: px(COMPASS),
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(Color::srgba(0.05, 0.06, 0.10, 0.85)),
        BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.35)),
        children![(
            Node {
                width: percent(100),
                height: percent(100),
                ..default()
            },
            ImageNode::new(needle.clone()),
            UiTransform::default(),
            Compass(map),
        )],
    ));
}

/// The needle's red end to the north (the world's -z) of the picture under it.
fn turn_compass(maps: Query<&Picture>, mut needles: Query<(&Compass, &mut UiTransform)>) {
    for (needle, mut t) in &mut needles {
        if let Some(map) = maps.get(needle.0).ok().and_then(|m| m.shown()) {
            t.set_if_neq(UiTransform::from_rotation(Rot2::degrees(map.turn(Vec3::NEG_Z))));
        }
    }
}

/// The hands' turns [deg clockwise from 12]: hour, minute, second (a sweep), from a Rome
/// clock time.
pub fn hand_angles(h: u32, m: u32, s: f64) -> (f32, f32, f32) {
    let s = s as f32;
    let m = m as f32 + s / 60.0;
    ((h % 12) as f32 * 30.0 + m * 0.5, m * 6.0, s * 6.0)
}

/// The date above the hub ("21 DEC") and the year, for a day number (days since
/// 1970; the HUD font is ASCII).
pub fn date_words(day: i64) -> (String, String) {
    const MO: [&str; 12] = [
        "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
    ];
    let (y, m, d) = crate::solar::civil_from_days(day);
    (format!("{d} {}", MO[m as usize - 1]), y.to_string())
}

/// Every view's clock shows the sky's one time.
fn update_clock(
    clock: Option<Res<SkyClock>>,
    mut hands: ParamSet<(
        Query<&mut UiTransform, With<HourHand>>,
        Query<&mut UiTransform, With<MinuteHand>>,
        Query<&mut UiTransform, With<SecondHand>>,
    )>,
    mut date: Query<&mut Text, (With<DateText>, Without<YearText>)>,
    mut year: Query<&mut Text, (With<YearText>, Without<DateText>)>,
) {
    let _t = crate::bench::timer(crate::bench::Slot::Hud);
    let Some(clock) = clock else { return };
    if date.is_empty() {
        return;
    }
    let t = clock.shown(now_unix());
    let (day, h, m) = crate::solar::local_hm(t);
    let (ah, am, as_) = hand_angles(h, m, t.rem_euclid(60.0));
    fn turn<'a>(q: impl Iterator<Item = Mut<'a, UiTransform>>, a: f32) {
        let r = Rot2::degrees(a);
        for mut tr in q {
            if tr.rotation != r {
                tr.rotation = r;
            }
        }
    }
    turn(hands.p0().iter_mut(), ah);
    turn(hands.p1().iter_mut(), am);
    turn(hands.p2().iter_mut(), as_);
    let (d, y) = date_words(day);
    for mut x in &mut date {
        if x.0 != d {
            x.0 = d.clone();
        }
    }
    for mut x in &mut year {
        if x.0 != y {
            x.0 = y.clone();
        }
    }
}

/// The body's roll (right side down positive) and pitch (nose up positive) [deg] from its
/// turn (the chassis' x forward, y up, z right).
pub fn roll_pitch_deg(q: Quat) -> (f32, f32) {
    let fwd = q * Vec3::X;
    let right = q * Vec3::Z;
    (
        (-right.y).clamp(-1.0, 1.0).asin().to_degrees(),
        fwd.y.clamp(-1.0, 1.0).asin().to_degrees(),
    )
}

fn update_incline(
    sim: Res<crate::SimRes>,
    rewind: Res<crate::replay::Rewind>,
    views: Views,
    mut q: ParamSet<(
        Query<(&ViewId, &mut UiTransform), With<BallRoll>>,
        Query<(&ViewId, &mut UiTransform), With<RollMarks>>,
        Query<(&ViewId, &mut UiTransform), With<BallPitch>>,
    )>,
) {
    let _t = crate::bench::timer(crate::bench::Slot::Hud);
    for (view, i) in views.iter() {
        let (car, _) = crate::camera::shown_car(&sim.0, &rewind, i);
        let (roll, pitch) = roll_pitch_deg(car.rotation);
        // The horizon stays level as the car rolls: on the screen it turns the other way
        // (the UI's turns are clockwise); nose up, it sinks.
        let r = Rot2::degrees(-roll.clamp(-SCALE_END_DEG - 5.0, SCALE_END_DEG + 5.0));
        for (_, mut tr) in q.p0().iter_mut().filter(|p| *p.0 == view) {
            if tr.rotation != r {
                tr.rotation = r;
            }
        }
        for (_, mut tr) in q.p1().iter_mut().filter(|p| *p.0 == view) {
            if tr.rotation != r {
                tr.rotation = r;
            }
        }
        let dy = pitch.clamp(-SCALE_END_DEG, SCALE_END_DEG) * PX_PER_DEG;
        for (_, mut tr) in q.p2().iter_mut().filter(|p| *p.0 == view) {
            let t = Val2::px(0.0, dy);
            if tr.translation != t {
                tr.translation = t;
            }
        }
    }
}

/// The clock's drag and wheel (`ClockDrag::turn`), and the date's clicks.
#[derive(Default)]
struct ClockDrag {
    /// The view whose clock it is, while dragging.
    view: ViewId,
    /// The pointer's last angle round the hub [deg clockwise from 12], while dragging.
    last: Option<f32>,
    /// Minutes turned and not yet stepped.
    acc: f32,
    /// Wheel notches not yet stepped.
    wheel: f32,
    /// A button went down off the clock: the mouse is the view's (an orbit) until released.
    pressed_elsewhere: bool,
    /// The knob being dragged, and the pointer's height where it last stepped [px].
    key: Option<(ClockKey, f32)>,
}

impl ClockDrag {
    /// Its hands or a knob are being turned.
    fn busy(&self) -> bool {
        self.last.is_some() || self.key.is_some()
    }
}

/// A knob dragged from height `y0` to `y` [px, down]: whole steps up (positive) or down
/// of `per` pixels each, and the height they leave the next step counted from.
pub fn drag_steps(y0: f32, y: f32, per: f32) -> (i32, f32) {
    let n = ((y0 - y) / per).trunc();
    (n as i32, y0 - n * per)
}

/// A knob stepped `n` times (NOW: back to the computer's clock and date).
fn step_key(clock: &mut SkyClock, k: ClockKey, n: i32) {
    match k {
        ClockKey::Now => clock.reset(),
        ClockKey::Hour => clock.nudge(SHIFT_STEP_MIN * n),
        ClockKey::Day => clock.step_day(n),
        ClockKey::Month => clock.step_month(n, now_unix()),
    }
}

/// The pointer's angle round a centre [deg clockwise from 12] (screen y down).
pub fn pointer_angle(at: Vec2, centre: Vec2) -> f32 {
    let d = at - centre;
    d.x.atan2(-d.y).to_degrees()
}

/// Minutes for a turn of the pointer from `from` to `to` [deg] (a whole turn is 12 h),
/// the short way round.
pub fn drag_minutes(from: f32, to: f32) -> f32 {
    let d = (to - from + 540.0).rem_euclid(360.0) - 180.0;
    d * 2.0
}

/// Where the pointer is on a clock, for the hint, the rim and the cursor.
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClockHover {
    #[default]
    Off,
    Face,
    Date,
    /// Its hands are being turned.
    Turning,
    /// A corner button (being turned or not).
    Key(ClockKey),
}

/// The pointer on the clocks: which view's it is on (or turning), and where.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct ClockPointer {
    pub view: ViewId,
    pub on: ClockHover,
}

impl ClockPointer {
    /// Where the pointer is on view `v`'s clock.
    fn over(&self, v: ViewId) -> ClockHover {
        if v == self.view {
            self.on
        } else {
            ClockHover::Off
        }
    }
}

/// The shown date and time: "21 JUN 2027  14:45".
fn shown_words(shown: f64) -> String {
    let (day, h, m) = crate::solar::local_hm(shown);
    let (d, y) = date_words(day);
    format!("{d} {y}  {h:02}:{m:02}")
}

/// The hint's words for where the pointer is (the time set while the hands turn).
pub fn hint_text(hover: ClockHover, shown: f64) -> String {
    match hover {
        ClockHover::Off => String::new(),
        ClockHover::Face => {
            "drag the hands to set the time\nwheel: 5 min   right-click: now".into()
        }
        ClockHover::Date => {
            "click left / right: a day back / on\nwheel: day by day   right-click: now".into()
        }
        ClockHover::Turning => shown_words(shown),
        ClockHover::Key(ClockKey::Now) => {
            "back to the computer's clock and date\n(a run with --time: back to that time)".into()
        }
        ClockHover::Key(k) => {
            let unit = match k {
                ClockKey::Hour => "time, 5 min a step",
                ClockKey::Day => "day",
                _ => "month",
            };
            format!("{unit}: wheel, or drag up / down\n{}", shown_words(shown))
        }
    }
}

/// The rim lit, the hint shown and the cursor changed while the pointer is on the clock.
#[allow(clippy::too_many_arguments)]
fn show_hover(
    pointer: Res<ClockPointer>,
    clock: Option<Res<SkyClock>>,
    mut rim: Query<(&ViewId, &mut BorderColor), With<ClockFace>>,
    mut keys: Query<(&ViewId, &ClockKey, &mut BorderColor), Without<ClockFace>>,
    mut date: Query<(&ViewId, &mut TextColor), With<DateText>>,
    mut hint: Query<(&ViewId, &mut Node, &Children), With<ClockHint>>,
    children: Query<&Children>,
    mut texts: Query<&mut Text>,
    mut last: Local<ClockPointer>,
) {
    let shown = clock.map(|c| c.shown(now_unix())).unwrap_or(0.0);
    for (v, mut n, kids) in &mut hint {
        let h = pointer.over(*v);
        let d = if h == ClockHover::Off {
            Display::None
        } else {
            Display::Flex
        };
        if n.display != d {
            n.display = d;
        }
        let words = hint_text(h, shown);
        for bg in kids.iter() {
            for t in children.get(bg).into_iter().flat_map(|c| c.iter()) {
                if let Ok(mut x) = texts.get_mut(t) {
                    if x.0 != words {
                        x.0 = words.clone();
                    }
                }
            }
        }
    }
    if *last == *pointer {
        return;
    }
    *last = *pointer;
    for (v, mut b) in &mut rim {
        let c = if pointer.over(*v) == ClockHover::Off {
            crate::hud::RIM
        } else {
            RIM_LIT
        };
        *b = BorderColor::all(c);
    }
    for (v, k, mut b) in &mut keys {
        let lit = pointer.over(*v) == ClockHover::Key(*k);
        *b = BorderColor::all(if lit { RIM_LIT } else { crate::hud::RIM });
    }
    for (v, mut t) in &mut date {
        t.0 = if pointer.over(*v) == ClockHover::Date {
            RIM_LIT
        } else {
            WHITE
        };
    }
}

#[allow(clippy::too_many_arguments)]
fn clock_input(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    buttons: Res<ButtonInput<MouseButton>>,
    scroll: Res<AccumulatedMouseScroll>,
    huds: HudCams,
    faces: FaceQuery,
    dates: DateQuery,
    keys: KeyQuery,
    clock: Option<ResMut<SkyClock>>,
    flags: Res<crate::UiFlags>,
    mut cap: ResMut<crate::UiCapture>,
    offscreen: Option<Res<crate::camera::OffscreenTarget>>,
    mut pointer: ResMut<ClockPointer>,
    mut st: Local<ClockDrag>,
) {
    // The clock turned stays the one until it is let go; else the one of the view under
    // the pointer. (In physical pixels from the view's corner, as the UI's layout.)
    let window = windows.single().ok();
    let at = window.and_then(|w| w.cursor_position().map(|p| p * w.scale_factor()));
    if !st.busy() {
        st.view = at.map_or(ViewId::FIRST, |p| under(&huds, p));
    }
    let view = st.view;
    let mut now = ClockHover::Off;
    clock_pointer(
        window.map(|w| (w.scale_factor(), at.map(|p| in_view(&huds, view, p)))),
        &buttons,
        &scroll,
        view,
        &faces,
        &dates,
        &keys,
        clock,
        &flags,
        &mut cap,
        offscreen.is_some(),
        &mut st,
        &mut now,
    );
    let now = ClockPointer { view, on: now };
    if now != *pointer {
        *pointer = now;
    }
}

type FaceQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static ViewId,
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
    ),
    With<ClockFace>,
>;
type DateQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static ViewId,
        &'static ComputedNode,
        &'static UiGlobalTransform,
    ),
    With<DateText>,
>;
type KeyQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static ViewId,
        &'static ClockKey,
        &'static ComputedNode,
        &'static UiGlobalTransform,
    ),
>;

/// The pointer on view `view`'s clock: `window` is the window's scale factor and the
/// pointer from the view's corner [physical pixels] (`None`: off the window).
#[allow(clippy::too_many_arguments)]
fn clock_pointer(
    window: Option<(f32, Option<Vec2>)>,
    buttons: &ButtonInput<MouseButton>,
    scroll: &AccumulatedMouseScroll,
    view: ViewId,
    faces: &FaceQuery,
    dates: &DateQuery,
    keys: &KeyQuery,
    clock: Option<ResMut<SkyClock>>,
    flags: &crate::UiFlags,
    cap: &mut crate::UiCapture,
    offscreen: bool,
    st: &mut ClockDrag,
    hover: &mut ClockHover,
) {
    let Some(mut clock) = clock else { return };
    let held = buttons.pressed(MouseButton::Left);
    if !held && st.busy() {
        // A drag ends: its time is saved once.
        clock.hold_saves(false);
    }
    if !held {
        st.key = None;
        st.last = None;
        st.acc = 0.0;
    }
    if !buttons.any_pressed([MouseButton::Left, MouseButton::Right]) {
        st.pressed_elsewhere = false;
    }
    // (Under the globe or in note mode, everything else holds still and owns the mouse; a
    // hidden or unplaced face, as on the touch layer, takes nothing.)
    let face = faces.iter().find(|f| *f.0 == view);
    let (Some((scale, at)), Some((_, node, tr, seen))) = (window, face) else {
        return;
    };
    if offscreen || flags.frozen || !seen.get() || node.size().x <= 0.0 {
        if st.last.take().is_some() | st.key.take().is_some() {
            clock.hold_saves(false);
        }
        return;
    }
    let Some(at) = at else { return };
    let centre = tr.translation;
    let key = keys
        .iter()
        .filter(|k| *k.0 == view)
        .find(|(_, _, n, t)| at.distance(t.translation) <= n.size().x * 0.5 + 1.0)
        .map(|(_, k, _, _)| *k);
    let over = key.is_some() || at.distance(centre) <= node.size().x * 0.5;
    if buttons.any_just_pressed([MouseButton::Left, MouseButton::Right]) && !over {
        // A drag begun on the view (an orbit) keeps the mouse while it crosses the clock.
        st.pressed_elsewhere = true;
    }
    if !st.busy() && (!over || cap.pointer || st.pressed_elsewhere) {
        st.wheel = 0.0;
        return;
    }
    // The camera leaves the pointer to the clock while it is over it or turning it.
    cap.pointer = true;
    // A corner button: NOW on a click; a knob dragged up or down, or the wheel over it.
    if let Some((k, y0)) = st.key {
        let (n, y) = drag_steps(y0, at.y, KEY_DRAG_PX * scale);
        if n != 0 {
            step_key(&mut clock, k, n);
            st.key = Some((k, y));
        }
        *hover = ClockHover::Key(k);
        st.wheel = 0.0;
        return;
    }
    if let (Some(k), true) = (key, st.last.is_none()) {
        if buttons.just_pressed(MouseButton::Right) {
            clock.reset();
        }
        if buttons.just_pressed(MouseButton::Left) {
            if k == ClockKey::Now {
                clock.reset();
            } else {
                st.key = Some((k, at.y));
                clock.hold_saves(true);
            }
        }
        *hover = ClockHover::Key(k);
        st.wheel += match scroll.unit {
            MouseScrollUnit::Line => scroll.delta.y,
            MouseScrollUnit::Pixel => scroll.delta.y / 40.0,
        };
        let n = st.wheel.trunc();
        if n != 0.0 {
            st.wheel -= n;
            if k != ClockKey::Now {
                step_key(&mut clock, k, n as i32);
            }
        }
        return;
    }
    let date = dates.iter().find(|d| *d.0 == view);
    let on_date = date.is_some_and(|(_, n, t)| {
        let half = n.size() * 0.5 + Vec2::new(12.0, 4.0) * scale;
        let d = (at - t.translation).abs();
        d.x <= half.x && d.y <= half.y
    });
    let date_x = date.map_or(centre.x, |(.., t)| t.translation.x);
    if buttons.just_pressed(MouseButton::Right) {
        clock.reset();
    }
    if buttons.just_pressed(MouseButton::Left) {
        if on_date {
            clock.step_day(if at.x < date_x { -1 } else { 1 });
        } else {
            st.last = Some(pointer_angle(at, centre));
            clock.hold_saves(true);
        }
    }
    if let Some(last) = st.last {
        let now = pointer_angle(at, centre);
        st.acc += drag_minutes(last, now);
        st.last = Some(now);
        let step = SHIFT_STEP_MIN as f32;
        let n = (st.acc / step).trunc();
        if n != 0.0 {
            clock.nudge(n as i32 * SHIFT_STEP_MIN);
            st.acc -= n * step;
        }
    }
    *hover = if st.last.is_some() {
        ClockHover::Turning
    } else if on_date {
        ClockHover::Date
    } else {
        ClockHover::Face
    };
    st.wheel += match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / 40.0,
    };
    let n = st.wheel.trunc();
    if n != 0.0 {
        st.wheel -= n;
        if on_date {
            clock.step_day(n as i32);
        } else {
            clock.nudge(n as i32 * SHIFT_STEP_MIN);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hands_and_date() {
        assert_eq!(hand_angles(15, 30, 0.0), (105.0, 180.0, 0.0));
        assert_eq!(hand_angles(0, 0, 30.0), (0.25, 3.0, 180.0));
        // 2026-12-21 is day 20_808.
        assert_eq!(
            date_words(20_808),
            ("21 DEC".to_string(), "2026".to_string())
        );
        assert_eq!(date_words(0).0, "1 JAN");
    }

    #[test]
    fn the_hint_says_what_the_pointer_does() {
        assert_eq!(hint_text(ClockHover::Off, 0.0), "");
        assert!(hint_text(ClockHover::Face, 0.0).starts_with("drag the hands"));
        assert!(hint_text(ClockHover::Date, 0.0).contains("a day back / on"));
        let t = crate::solar::unix_from_local(2027, 6, 21, 14, 45);
        assert_eq!(hint_text(ClockHover::Turning, t), "21 JUN 2027  14:45");
    }

    #[test]
    fn knob_drags_step_per_16_pixels() {
        assert_eq!(drag_steps(100.0, 90.0, 16.0), (0, 100.0), "not yet a step");
        assert_eq!(drag_steps(100.0, 60.0, 16.0), (2, 68.0), "up 40: two on, 8 kept");
        assert_eq!(drag_steps(100.0, 117.0, 16.0), (-1, 116.0), "down: back");
        // (on a screen of twice the pixels a step is 32)
        assert_eq!(drag_steps(100.0, 68.0, 32.0), (1, 68.0));
    }

    #[test]
    fn drag_turns_the_short_way() {
        let c = Vec2::ZERO;
        assert_eq!(pointer_angle(Vec2::new(0.0, -1.0), c), 0.0);
        assert_eq!(pointer_angle(Vec2::new(1.0, 0.0), c), 90.0);
        // A quarter turn clockwise is three hours on; across 12 the short way.
        assert_eq!(drag_minutes(0.0, 90.0), 180.0);
        assert_eq!(drag_minutes(170.0, -170.0), 40.0);
        assert_eq!(drag_minutes(-170.0, 170.0), -40.0);
    }

    #[test]
    fn roll_and_pitch_signs() {
        // Nose up 10 degrees: a turn about the right (z) axis, x towards y.
        let (r, p) = roll_pitch_deg(Quat::from_rotation_z(10f32.to_radians()));
        assert!(r.abs() < 1e-4 && (p - 10.0).abs() < 1e-4, "{r} {p}");
        // Right side down 10 degrees: about the forward (x) axis, z towards -y.
        let (r, p) = roll_pitch_deg(Quat::from_rotation_x(10f32.to_radians()));
        assert!((r - 10.0).abs() < 1e-4 && p.abs() < 1e-4, "{r} {p}");
    }

    #[test]
    fn mask_is_clear_inside_the_ball_and_outside_the_face() {
        let img = ball_mask_image();
        let data = img.data.as_ref().unwrap();
        let n = (2.0 * R) as usize;
        let alpha = |x: usize, y: usize| data[(y * n + x) * 4 + 3];
        assert_eq!(alpha(n / 2, n / 2), 0);
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(n / 2, 2), 255);
    }

    #[test]
    fn the_needle_is_red_up_white_down() {
        let img = needle_image();
        let d = img.data.as_ref().unwrap();
        let px = |x: usize, y: usize| &d[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        let (top, bottom, side) = (px(32, 12), px(32, 52), px(2, 32));
        assert!(top[0] > 200 && top[1] < 60 && top[3] == 255, "red tip {top:?}");
        assert!(bottom[0] > 200 && bottom[1] > 200 && bottom[3] == 255, "white tail {bottom:?}");
        assert_eq!(side[3], 0, "clear beside it");
    }

    /// North on the heading-up map: up, left, down and right for a car heading north,
    /// east, south and west.
    #[test]
    fn the_compass_turns_to_north_with_the_map() {
        use bevy::ecs::system::RunSystemOnce;
        let mut w = World::new();
        w.init_resource::<Assets<Image>>();
        w.insert_resource(Time::<()>::default());
        w.run_system_once(|mut c: Commands, mut images: ResMut<Assets<Image>>| {
            let profile = crate::views::Profile {
                light: crate::views::Light::Flat,
                place: crate::views::Place::Picture { rate: None },
            };
            crate::views::spawn_view(&mut c, &mut images, default(), profile);
        })
        .unwrap();
        let mut maps = w.query_filtered::<Entity, With<Picture>>();
        let map = maps.single(&w).unwrap();
        let needle = w.spawn((Compass(map), UiTransform::default())).id();
        for (heading, deg) in [
            (Vec3::NEG_Z, 0.0f32),
            (Vec3::X, -90.0),
            (Vec3::Z, 180.0),
            (Vec3::NEG_X, 90.0),
        ] {
            let at = Transform::from_xyz(0.0, 9.0, 0.0).looking_at(Vec3::ZERO, heading);
            w.get_mut::<Picture>(map).unwrap().show = Some((at, default()));
            w.run_system_once(crate::views::draw_pictures).unwrap();
            w.run_system_once(turn_compass).unwrap();
            let turn = w.get::<UiTransform>(needle).unwrap().rotation;
            let off = turn.angle_to(Rot2::degrees(deg));
            assert!(off.abs() < 1e-3, "{heading}: {turn:?}");
        }
    }
}
