//! The dash's lamp and knobs, beside the speedometer and the rev counter, each with its
//! name under it, each doing with a click what its key does: a green lamp lit while the
//! input aids are on, a click turns them on or off (not shown with a wheel, which has
//! none); on a car with a 4x4 lever an amber 4X4 lamp, lit with four-wheel drive engaged,
//! a click works the lever; toggle switches for HELP (the help card), CAMERA (the next
//! camera) and, on a car with a roof that opens, ROOF: a round base with a short lever,
//! up while the help card shows or the roof is open, down otherwise; CAMERA's lever flicks
//! up at a click and springs back.
//!
//! Between the two dials, where their rims leave room, stand the lamps' switches: LIGHTS at
//! the top, up while they are on, and the beam at the bottom, up and named HIGH for the main
//! beam, down and named LOW for the dipped one (moved with the lights off, it holds for when
//! they come on). In the dials' outer top corners the turn signals' green arrows flash with
//! them; a click on one pushes the stalk.
//!
//! The pointer over one lights it and shows a hand. Not on the touch layer, which has buttons
//! of its own.
//!
//! The look, by eye, after the period's dashboards: a jewelled lamp in a chrome bezel, a
//! black knob in a chrome ring with a chrome cap; the shapes and the light are our own.

use crate::hud::{text, DIM, NEEDLE};
use crate::lamp_switches::Side;
use crate::views::{in_view, under, Follows, HudCams, ViewId, Views};
use bevy::prelude::*;
use bevy::ui::UiGlobalTransform;

pub struct DashPlugin;

impl Plugin for DashPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<KnobHover>()
            .init_resource::<Flick>()
            .add_systems(Update, knob_input.before(crate::Stage::Camera))
            .add_systems(Update, (update_dash, hud_cursor).in_set(crate::Stage::Hud));
    }
}

/// The knob's diameter, chrome ring included [px].
const KNOB: f32 = 30.0;
/// The lamp's diameter, bezel included [px].
const LAMP: f32 = 24.0;
/// The column's width [px].
pub const COLUMN_W: f32 = 54.0;
/// The aids lamp lit, and dark.
const LAMP_ON: Color = Color::srgb(0.30, 1.0, 0.45);
const LAMP_OFF: Color = Color::srgb(0.04, 0.13, 0.07);
/// The 4x4 lamp lit (amber, apart from the aids' green), and dark.
const AMBER_ON: Color = Color::srgb(1.0, 0.68, 0.12);
const AMBER_OFF: Color = Color::srgb(0.16, 0.09, 0.02);

/// What a knob does.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Knob {
    /// The aids lamp.
    Aids,
    /// The 4x4 lamp: four-wheel drive engaged; 4X4 LOW under it in the low range.
    FourWd,
    Help,
    Camera,
    /// The car's own control (none on a car without one).
    Own,
    /// The car's lamps, on or off, and which beam.
    Lights,
    Beam,
    /// A turn signal's arrow.
    Signal(Side),
}

impl Knob {
    /// The lamps, at the top.
    pub const LAMPS: [Knob; 2] = [Knob::Aids, Knob::FourWd];
    /// The knobs under the lamps.
    pub const ALL: [Knob; 3] = [Knob::Help, Knob::Camera, Knob::Own];

    /// The switches between the dials, from the top.
    pub const BETWEEN: [Knob; 2] = [Knob::Lights, Knob::Beam];
    /// The arrows, in the dials' outer top corners.
    pub const ARROWS: [Knob; 2] = [Knob::Signal(Side::Left), Knob::Signal(Side::Right)];

    /// A lamp's colours, lit and dark (None: a knob).
    fn lamp(self) -> Option<(Color, Color)> {
        match self {
            Knob::Aids => Some((LAMP_ON, LAMP_OFF)),
            Knob::FourWd => Some((AMBER_ON, AMBER_OFF)),
            _ => None,
        }
    }

    /// Its name under it, on a car of `kind` (None: not on that car).
    pub fn name(self, kind: crate::cars::CarKind) -> Option<&'static str> {
        match self {
            Knob::Aids => Some("AIDS"),
            Knob::FourWd => kind.has_transfer().then_some("4X4"),
            Knob::Help => Some("HELP"),
            Knob::Camera => Some("CAMERA"),
            // (the lever is the 4X4 lamp)
            Knob::Own => crate::cars::has_sunroof(kind).then_some("ROOF"),
            Knob::Lights => Some("LIGHTS"),
            // (HIGH while the lever is up, `update_dash`)
            Knob::Beam => Some("LOW"),
            Knob::Signal(_) => None,
        }
    }
}

/// The knob under the pointer, and the view whose dash it is on.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct KnobHover(pub Option<(ViewId, Knob)>);

/// The column of lamp and knobs, and what stands between the dials (hidden on the touch
/// layer).
#[derive(Component)]
struct DashColumn;
/// A turn signal's arrow.
#[derive(Component)]
struct Arrow(Side);
/// The arrows' size [px], and their colour dark (lit they have the aids lamp's green).
const ARROW: f32 = 22.0;
const ARROW_DARK: Color = Color::srgb(0.13, 0.27, 0.17);
/// A toggle switch's lever: up for on (HELP: the card shown; ROOF: open), down for off;
/// CAMERA flicks up and springs back.
#[derive(Component)]
struct Lever(Knob);
/// The lever's tip.
#[derive(Component)]
struct LeverTip;
/// The lever's width and length from the bushing [px].
const LEVER_W: f32 = 5.0;
const LEVER_L: f32 = 13.0;
const LEVER: Color = Color::srgb(0.62, 0.64, 0.68);
const LEVER_TIP: Color = Color::srgb(0.82, 0.84, 0.88);
/// How long CAMERA's lever stays up after a click [s].
const FLICK_S: f64 = 0.25;

/// Where the mouse button held went down.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Press {
    #[default]
    None,
    OnKnob,
    Elsewhere,
}

/// Whose CAMERA lever was flicked last, and when (real time) [s].
#[derive(Resource, Default)]
struct Flick(Option<(ViewId, f64)>);

/// A lamp's glass.
#[derive(Component)]
struct LampGlass(Knob);
/// A knob with its name (hidden on a car without it).
#[derive(Component)]
struct KnobSlot(Knob);
/// A knob's name, lit under the pointer.
#[derive(Component)]
struct KnobName(Knob);

/// The chrome pictures: a bezel ring (the lamp's) and a knob (ring, black face, cap).
#[derive(Clone)]
pub struct DashImages {
    pub bezel: Handle<Image>,
    pub knob: Handle<Image>,
    /// An arrow to the left and one to the right, white (`ImageNode::color` paints them).
    pub arrows: [Handle<Image>; 2],
}

impl DashImages {
    pub fn new(images: &mut Assets<Image>) -> Self {
        DashImages {
            bezel: images.add(chrome_image(LAMP, Part::Bezel)),
            knob: images.add(chrome_image(KNOB, Part::Knob)),
            arrows: [-1.0, 1.0].map(|side| images.add(arrow_image(side))),
        }
    }
}

/// A lamp with its name: bezel over a glass disc, with the glass's own glint.
fn spawn_lamp(c: &mut ChildSpawnerCommands, img: &DashImages, k: Knob, view: ViewId) {
    c.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(2),
            ..default()
        },
        KnobSlot(k),
        view,
    ))
    .with_children(|l| {
        l.spawn((
            Node {
                width: px(LAMP),
                height: px(LAMP),
                ..default()
            },
            k,
            view,
        ))
        .with_children(|g| {
            g.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(4),
                    top: px(4),
                    width: px(LAMP - 8.0),
                    height: px(LAMP - 8.0),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(k.lamp().map_or(Color::BLACK, |l| l.1)),
                BoxShadow::default(),
                LampGlass(k),
                view,
            ));
            g.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(7),
                    top: px(7),
                    width: px(4),
                    height: px(3),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.55)),
            ));
            g.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: px(LAMP),
                    height: px(LAMP),
                    ..default()
                },
                ImageNode::new(img.bezel.clone()),
            ));
        });
        l.spawn((text("", 9.0, DIM), KnobName(k), view));
    });
}

/// An arrow to `side` (-1 left, 1 right): a head and a short shaft.
fn arrow_image(side: f32) -> Image {
    crate::instruments::smooth_image(44, |x, y| {
        let (along, across) = (x * side, y.abs());
        let head = (0.0..0.95).contains(&along) && across < 0.95 - along;
        let shaft = (-0.85..=0.0).contains(&along) && across < 0.42;
        (head || shaft).then_some([1.0; 3])
    })
}

/// Over `view`'s dials (`between` wide together, `hud::DIAL` high, `pad` in from their
/// panel's corner): the lamps' switches where the rims leave room, the arrows in the corners.
pub fn spawn_between(
    p: &mut ChildSpawnerCommands,
    img: &DashImages,
    view: ViewId,
    pad: f32,
    between: f32,
) {
    p.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: px(pad),
            top: px(pad),
            width: px(between),
            height: px(crate::hud::DIAL),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        },
        DashColumn,
    ))
    .with_children(|c| {
        for k in Knob::BETWEEN {
            spawn_switch(c, img, k, view);
        }
        for (i, k) in Knob::ARROWS.into_iter().enumerate() {
            let Knob::Signal(side) = k else { continue };
            let edge = [px(0), Val::Auto];
            c.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: px(0),
                    left: edge[i],
                    right: edge[1 - i],
                    width: px(ARROW),
                    height: px(ARROW),
                    ..default()
                },
                ImageNode::new(img.arrows[i].clone()).with_color(ARROW_DARK),
                Arrow(side),
                k,
                view,
            ));
        }
    });
}

/// The column beside `view`'s dials: the lamps (AIDS; 4X4 on a car with the lever), then
/// HELP, CAMERA and the car's ROOF where it has one.
pub fn spawn(p: &mut ChildSpawnerCommands, img: &DashImages, view: ViewId) {
    p.spawn((
        Node {
            width: px(COLUMN_W),
            height: px(crate::hud::DIAL),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        },
        DashColumn,
    ))
    .with_children(|c| {
        for k in Knob::LAMPS {
            spawn_lamp(c, img, k, view);
        }
        for k in Knob::ALL {
            spawn_switch(c, img, k, view);
        }
    });
}

/// A toggle switch with its name.
fn spawn_switch(c: &mut ChildSpawnerCommands, img: &DashImages, k: Knob, view: ViewId) {
    c.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(2),
            ..default()
        },
        KnobSlot(k),
        view,
    ))
    .with_children(|b| {
        b.spawn((
            Node {
                width: px(KNOB),
                height: px(KNOB),
                ..default()
            },
            ImageNode::new(img.knob.clone()),
            k,
            view,
        ))
        .with_children(|t| {
            // The lever, from the bushing up or down, its tip wider.
            t.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px((KNOB - LEVER_W) * 0.5),
                    top: px(KNOB * 0.5),
                    width: px(LEVER_W),
                    height: px(LEVER_L),
                    border_radius: BorderRadius::all(px(2)),
                    ..default()
                },
                BackgroundColor(LEVER),
                Lever(k),
                view,
            ))
            .with_children(|l| {
                l.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(-1.5),
                        bottom: px(-1),
                        width: px(LEVER_W + 3.0),
                        height: px(5),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(LEVER_TIP),
                    LeverTip,
                ));
            });
        });
        b.spawn((text("", 9.0, DIM), KnobName(k), view));
    });
}

#[derive(Clone, Copy)]
enum Part {
    Bezel,
    Knob,
}

/// A chrome part drawn at twice the HUD's pixels, lit from the upper left (a look chosen
/// by eye): the bezel is a rounded ring whose outer slope shines at the upper left and
/// inner slope at the lower right; the knob is that ring round a black glossy face with a
/// soft glint, and a small chrome cap in the middle.
fn chrome_image(size: f32, part: Part) -> Image {
    const K: f32 = 2.0;
    let n = (size * K) as usize;
    let c = size * K * 0.5;
    let r_out = c;
    let (r_ring, r_cap) = match part {
        Part::Bezel => (c - 4.0 * K, 0.0),
        Part::Knob => (c - 4.0 * K, 4.0 * K),
    };
    let light = Vec2::new(-1.0, -1.0).normalize();
    let mut data = vec![0u8; n * n * 4];
    let chrome = |slope: f32, l: f32| {
        let lit = slope * l;
        (0.55 + 0.35 * lit + 0.5 * lit.max(0.0).powi(6)).clamp(0.0, 1.0)
    };
    for y in 0..n {
        for x in 0..n {
            let d = Vec2::new(x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let r = d.length();
            let l = if r > 0.0 {
                d.normalize().dot(light)
            } else {
                0.0
            };
            let edge = (r_out - r + 0.5).clamp(0.0, 1.0);
            let (b, a) = if r >= r_ring {
                // the ring: across it from -1 (facing in) to +1 (facing out)
                let t = (r - r_ring) / (r_out - r_ring);
                let mut b = chrome(2.0 * t - 1.0, l);
                if t < 0.15 {
                    b *= 0.4;
                }
                (
                    b,
                    edge * (r - r_ring + 0.5).clamp(0.0, 1.0).max(match part {
                        Part::Knob => 1.0,
                        Part::Bezel => 0.0,
                    }),
                )
            } else {
                match part {
                    Part::Bezel => (0.0, 0.0),
                    Part::Knob if r <= r_cap => {
                        let t = r / r_cap;
                        (chrome(t, l), 1.0)
                    }
                    Part::Knob => {
                        // the black face: a glint at the upper left
                        let g = (1.0 - (d / r_ring - light * 0.45).length() * 2.2).max(0.0);
                        (0.05 + 0.25 * g * g, 1.0)
                    }
                }
            };
            let i = (y * n + x) * 4;
            data[i] = (b * 0.92 * 255.0) as u8;
            data[i + 1] = (b * 0.94 * 255.0) as u8;
            data[i + 2] = (b * 255.0) as u8;
            data[i + 3] = (a * 255.0).round() as u8;
        }
    }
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

/// A click on a knob does what its key does; the pointer over one is the HUD's.
#[allow(clippy::too_many_arguments)]
fn knob_input(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    buttons: Res<ButtonInput<MouseButton>>,
    huds: HudCams,
    knobs: Query<(
        &ViewId,
        &Knob,
        &ComputedNode,
        &UiGlobalTransform,
        &InheritedVisibility,
    )>,
    mut flags: ResMut<crate::UiFlags>,
    mut cap: ResMut<crate::UiCapture>,
    mut views: Query<
        (&ViewId, &Follows, &mut crate::camera::CamState),
        With<crate::camera::MainCamera>,
    >,
    mut sim: ResMut<crate::SimRes>,
    choice: Res<crate::cars::CarChoice>,
    offscreen: Option<Res<crate::camera::OffscreenTarget>>,
    mut hover: ResMut<KnobHover>,
    (mut flick, real, mut press): (ResMut<Flick>, Res<Time<Real>>, Local<Press>),
    (mut ui, time): (ResMut<crate::control::ControlUi>, Res<Time>),
) {
    // (A press on a knob keeps the mouse until it is let go, and one begun elsewhere, an
    // orbit, keeps the view's while it crosses the column.)
    if !buttons.any_pressed([MouseButton::Left, MouseButton::Right, MouseButton::Middle]) {
        *press = Press::None;
    }
    let mut over = None;
    let at = windows
        .single()
        .ok()
        .and_then(|w| w.physical_cursor_position());
    if let (Some(at), None, false) = (at, offscreen, flags.frozen) {
        // (Each view's dash is laid out from the view's corner.)
        let view = under(&huds, at);
        let at = in_view(&huds, view, at);
        for (_, k, n, t, vis) in knobs.iter().filter(|k| *k.0 == view) {
            if !vis.get() || n.size().x <= 0.0 {
                continue;
            }
            let r = n.size().x * 0.5;
            if at.distance(t.translation) <= r + 2.0 {
                over = Some((view, *k));
            }
        }
    }
    let pressed_now =
        buttons.any_just_pressed([MouseButton::Left, MouseButton::Right, MouseButton::Middle]);
    if pressed_now && over.is_none() && *press == Press::None {
        *press = Press::Elsewhere;
    }
    // (The drawer's egui has the pointer where it lies over the HUD.)
    if (over.is_some() && cap.pointer) || *press == Press::Elsewhere {
        over = None;
    }
    if hover.0 != over {
        hover.0 = over;
    }
    if *press == Press::OnKnob {
        cap.pointer = true;
    }
    let Some((view, k)) = over else { return };
    cap.pointer = true;
    if pressed_now {
        *press = Press::OnKnob;
    }
    if !buttons.just_pressed(MouseButton::Left) {
        return;
    }
    // The knob works its view: that view's camera, the car it follows.
    let Some((_, follows, mut cam)) = views.iter_mut().find(|v| *v.0 == view) else {
        return;
    };
    let i = follows.car;
    match k {
        Knob::Help => flags.help = !flags.help,
        Knob::Camera => {
            cam.mode = cam.mode.next();
            flick.0 = Some((view, real.elapsed_secs_f64()));
        }
        Knob::Aids => sim.0.aids.traction = !sim.0.aids.traction,
        // (Paused, the 4x4 lever stays, as with its key; a roof still opens and closes.)
        Knob::FourWd if !flags.paused => {
            if let Some(said) = crate::transfer_lever::step(&mut sim.0.cars[i]) {
                ui.toast(said, time.elapsed_secs_f64() + 4.0);
            }
        }
        Knob::Own => {
            crate::input::open_close_sunroof(&sim.0, choice.persist);
        }
        Knob::FourWd => {}
        Knob::Lights => sim.0.cars[i].lamps.on = !sim.0.cars[i].lamps.on,
        Knob::Beam => sim.0.cars[i].lamps.high = !sim.0.cars[i].lamps.high,
        Knob::Signal(side) => sim.0.cars[i].lamps.push(side),
    }
}

/// Every view's column: the lamp lit with the aids, hidden with a wheel; the knob under
/// the pointer named in orange; the column hidden on the touch layer.
#[allow(clippy::too_many_arguments)]
fn update_dash(
    sim: Res<crate::SimRes>,
    wheel: Res<crate::wheel::WheelState>,
    hover: Res<KnobHover>,
    touch: Option<Res<crate::touch_view::TouchMode>>,
    mut column: Query<&mut Node, With<DashColumn>>,
    views: Views,
    mut glass: Query<(&ViewId, &LampGlass, &mut BackgroundColor, &mut BoxShadow)>,
    mut names: Query<(&ViewId, &KnobName, &mut TextColor, &mut Text)>,
    mut slots: Query<
        (&ViewId, &KnobSlot, &mut Node),
        (Without<DashColumn>, Without<Lever>, Without<LeverTip>),
    >,
    mut levers: Query<
        (&ViewId, &Lever, &mut Node, &Children),
        (Without<DashColumn>, Without<KnobSlot>),
    >,
    mut tips: Query<
        &mut Node,
        (
            With<LeverTip>,
            Without<Lever>,
            Without<DashColumn>,
            Without<KnobSlot>,
        ),
    >,
    mut arrows: Query<(&ViewId, &Arrow, &mut ImageNode)>,
    (flags, flick, real, rewind): (Res<crate::UiFlags>, Res<Flick>, Res<Time<Real>>, Res<crate::replay::Rewind>),
) {
    let on_touch = touch.is_some_and(|t| t.enabled);
    let shown = if on_touch {
        Display::None
    } else {
        Display::Flex
    };
    for mut n in &mut column {
        if n.display != shown {
            n.display = shown;
        }
    }
    let with_wheel = wheel.active.starts_with("wheel");
    for (view, i) in views.iter() {
        let car = &sim.0.cars[i];
        let kind = car.kind;
        // (Replaying: the lever's place then.)
        let place = match rewind.shown_of(i) {
            Some(r) => crate::transfer_lever::recorded(r.ch[crate::rewind::ch::TRANSFER]),
            None => car.car.transfer_place(),
        };
        for (_, l, mut n, kids) in levers.iter_mut().filter(|l| *l.0 == view) {
            let up = match l.0 {
                Knob::Help => flags.help,
                Knob::Camera => flick
                    .0
                    .is_some_and(|(v, t)| v == view && real.elapsed_secs_f64() - t < FLICK_S),
                Knob::Own => crate::cars::options::roof_open(kind).unwrap_or(false),
                Knob::Lights => car.lamps.on,
                Knob::Beam => car.lamps.high,
                _ => false,
            };
            let top = px(if up { KNOB * 0.5 - LEVER_L } else { KNOB * 0.5 });
            if n.top != top {
                n.top = top;
                for k in kids.iter() {
                    if let Ok(mut t) = tips.get_mut(k) {
                        // (the tip at the lever's free end)
                        t.top = if up { px(-1) } else { Val::Auto };
                        t.bottom = if up { Val::Auto } else { px(-1) };
                    }
                }
            }
        }
        for (_, s, mut n) in slots.iter_mut().filter(|s| *s.0 == view) {
            // (a wheel has no aids)
            let on_car = s.0.name(kind).is_some() && !(s.0 == Knob::Aids && with_wheel);
            let d = if on_car { Display::Flex } else { Display::None };
            if n.display != d {
                n.display = d;
            }
        }
        for (_, g, mut bg, mut sh) in glass.iter_mut().filter(|g| *g.0 == view) {
            let on = match g.0 {
                Knob::Aids => sim.0.aids.traction && !with_wheel,
                _ => kind.has_transfer() && place != m7_physics::TransferPlace::High2,
            };
            let Some((lit, dark)) = g.0.lamp() else {
                continue;
            };
            let c = if on { lit } else { dark };
            if bg.0 != c {
                bg.0 = c;
                *sh = if on {
                    BoxShadow::new(lit.with_alpha(0.7), px(0), px(0), px(1), px(7))
                } else {
                    BoxShadow::default()
                };
            }
        }
        for (_, a, mut n) in arrows.iter_mut().filter(|a| *a.0 == view) {
            let lit = car.lamps.flash(a.0, crate::lamps::of_kind(car.kind).flash);
            let c = match hover.0 == Some((view, Knob::Signal(a.0))) {
                _ if lit => LAMP_ON,
                true => NEEDLE,
                false => ARROW_DARK,
            };
            if n.color != c {
                n.color = c;
            }
        }
        for (_, k, mut t, mut words) in names.iter_mut().filter(|k| *k.0 == view) {
            let c = if hover.0 == Some((view, k.0)) {
                NEEDLE
            } else {
                DIM
            };
            if t.0 != c {
                t.0 = c;
            }
            let w = match k.0 {
                Knob::Beam if car.lamps.high => "HIGH",
                Knob::FourWd if k.0.name(kind).is_some() => crate::transfer_lever::lamp_word(place),
                k => k.name(kind).unwrap_or(""),
            };
            if words.0 != w {
                words.0 = w.into();
            }
        }
    }
}

/// The pointer's look over the HUD: a hand on the clock's face (closed while turning), a
/// pointing hand on the date and on the knobs.
fn hud_cursor(
    clock: Option<Res<crate::instruments::ClockPointer>>,
    knob: Res<KnobHover>,
    window: Query<Entity, With<bevy::window::PrimaryWindow>>,
    mut commands: Commands,
    mut last: Local<Option<bevy::window::SystemCursorIcon>>,
) {
    use crate::instruments::ClockHover;
    use bevy::window::{CursorIcon, SystemCursorIcon};
    let icon = match (clock.map(|c| c.on).unwrap_or_default(), knob.0) {
        (ClockHover::Turning, _) => SystemCursorIcon::Grabbing,
        (ClockHover::Face, _) => SystemCursorIcon::Grab,
        (ClockHover::Key(crate::instruments::ClockKey::Now), _) => SystemCursorIcon::Pointer,
        (ClockHover::Key(_), _) => SystemCursorIcon::NsResize,
        (ClockHover::Date, _) | (_, Some(_)) => SystemCursorIcon::Pointer,
        (ClockHover::Off, None) => SystemCursorIcon::Default,
    };
    if *last == Some(icon) || (last.is_none() && icon == SystemCursorIcon::Default) {
        return;
    }
    *last = Some(icon);
    if let Ok(w) = window.single() {
        commands.entity(w).try_insert(CursorIcon::System(icon));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knobs_are_named() {
        use crate::cars::CarKind;
        for kind in CarKind::ALL {
            let names: Vec<_> = Knob::ALL.iter().filter_map(|k| k.name(kind)).collect();
            let mut want = vec!["HELP", "CAMERA"];
            want.extend(crate::cars::has_sunroof(kind).then_some("ROOF"));
            assert_eq!(names, want, "{kind:?}");
            let lamps: Vec<_> = Knob::LAMPS.iter().filter_map(|k| k.name(kind)).collect();
            let mut want = vec!["AIDS"];
            want.extend(kind.has_transfer().then_some("4X4"));
            assert_eq!(lamps, want, "{kind:?}");
        }
    }

    #[test]
    fn the_bezel_is_a_ring_and_the_knob_is_whole() {
        let alpha = |img: &Image, x: usize, y: usize| {
            let n = img.width() as usize;
            img.data.as_ref().unwrap()[(y * n + x) * 4 + 3]
        };
        let b = chrome_image(LAMP, Part::Bezel);
        let k = chrome_image(KNOB, Part::Knob);
        let (nb, nk) = (b.width() as usize, k.width() as usize);
        // centre: clear in the bezel (the glass shows), solid in the knob
        assert_eq!(alpha(&b, nb / 2, nb / 2), 0);
        assert_eq!(alpha(&k, nk / 2, nk / 2), 255);
        // the ring, 2 px in from the edge: solid in both
        assert_eq!(alpha(&b, nb / 2, 4), 255);
        assert_eq!(alpha(&k, nk / 2, 4), 255);
        // the corner: clear
        assert_eq!(alpha(&b, 0, 0), 0);
        assert_eq!(alpha(&k, 0, 0), 0);
    }
}
