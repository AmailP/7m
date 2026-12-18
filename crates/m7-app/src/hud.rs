//! HUD in Bevy UI: speedometer and rev counter (twin dials, with the gear), g-g dot, tyre-load bars tinted by
//! slip, frame twist, pedal and steering bars, status line, FPS / physics-rate readout and
//! the live-tuning toasts and the replay tag (the key help is `help`).

use crate::camera::CamState;
use crate::car_view::ViewSettings;
use crate::{PhysRate, SimRes, UiFlags};
use bevy::prelude::*;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_hud).add_systems(
            Update,
            (respawn_dials, update_hud, update_control_hud)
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
const PANEL: Color = Color::srgba(0.05, 0.06, 0.10, 0.72);

/// The HUD's four root nodes, for the touch layer to place or hide (`touch_view::fit_hud`);
/// nothing reads it on the PC.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum HudRoot {
    /// Speedometer and rev counter, bottom left.
    Dials,
    /// Pedal and steering bars, bottom centre.
    Centre,
    /// g-g diagram, tyre loads and frame twist, bottom right.
    Gg,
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
struct GgDot;
#[derive(Component)]
struct TyreBar(usize);
#[derive(Component)]
enum PedalBar {
    Throttle,
    Brake,
    Handbrake,
}
#[derive(Component)]
struct SteerBar;
#[derive(Component)]
struct TwistText;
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
/// The timed run's readout on the circuit, in the yard and on the coast road
/// (`course_run`): the panel and its text.
#[derive(Component)]
pub struct RunPanel;
#[derive(Component)]
pub struct RunText;


fn text(s: &str, size: f32, colour: Color) -> (Text, TextFont, TextColor) {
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

/// A car change: the dials again with that car's scales.
fn respawn_dials(
    mut commands: Commands,
    sim: Res<SimRes>,
    mut shown: Local<Option<u32>>,
    q: Query<Entity, With<DialPanel>>,
) {
    let gen = sim.0.car_gen;
    if *shown == Some(gen) {
        return;
    }
    let first = shown.is_none();
    *shown = Some(gen);
    // (The panel is spawned with the start car's dials.)
    if first && sim.0.kind == crate::cars::CarKind::default() {
        return;
    }
    let d = sim.0.kind.dials();
    for e in &q {
        commands.entity(e).despawn_related::<Children>();
        commands.entity(e).with_children(|p| spawn_dials(p, &d));
    }
}

/// Gauge diameter [px], rim included (3 px each side).
const DIAL: f32 = 180.0;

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
    let white = Color::srgb(0.95, 0.95, 0.97);
    let dim = Color::srgb(0.7, 0.72, 0.8);
    let angle = |v: f32| -45.0 + 270.0 * (v / max).clamp(0.0, 1.0);
    let mut face = p.spawn((
        Node {
            width: px(DIAL),
            height: px(DIAL),
            border: UiRect::all(px(3)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(Color::srgb(0.035, 0.037, 0.05)),
        BorderColor::all(Color::srgb(0.62, 0.64, 0.70)),
    ));
    face.with_children(|d| {
        if let Some(red) = red_from {
            let mut r = red;
            while r <= max {
                dial_spoke(d, angle(r), 12.0, 5.0, Color::srgb(0.95, 0.15, 0.1));
                r += max / 80.0;
            }
        }
        let n = (max / minor).round() as i32;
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
        let m = (max / major).round() as i32;
        for k in 0..=m {
            let v = k as f32 * major;
            let label = number(v);
            let a = angle(v).to_radians();
            // Angle measured clockwise from 9 o'clock (the face is 174 px inside the rim).
            let (x, y) = (87.0 - 60.0 * a.cos(), 87.0 - 60.0 * a.sin());
            let w = 8.4 * label.len() as f32;
            d.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(x - w * 0.5),
                    top: px(y - 9.0),
                    ..default()
                },
                text(&label, 14.0, white),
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

fn spawn_hud(mut commands: Commands, minimap: Option<Res<crate::minimap::MinimapImage>>) {
    // Bottom-left: speedometer and rev counter side by side, as on the car's dash (the
    // start car's scales, the roadster's; `respawn_dials` changes them with the car).
    let dials = crate::cars::CarKind::default().dials();
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(16),
                bottom: px(16),
                padding: UiRect::all(px(10)),
                column_gap: px(10),
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(px(12)),
                ..default()
            },
            BackgroundColor(PANEL),
            DialPanel,
            HudRoot::Dials,
        ))
        .with_children(|p| spawn_dials(p, &dials));
    spawn_rest(&mut commands, minimap.as_deref());
}

/// The speedometer and the rev counter with a car's scales.
fn spawn_dials(p: &mut ChildSpawnerCommands, dials: &crate::cars::Dials) {
    let white = Color::srgb(0.95, 0.95, 0.97);
    let dim = Color::srgb(0.7, 0.72, 0.8);
    let needle_col = Color::srgb(1.0, 0.55, 0.05);
    {
        {
            let minor = dials.speedo_major / 4.0;
            let speedo = gauge(p, dials.speedo_max, minor, dials.speedo_major, |v| format!("{v:.0}"), None, "km/h", Speedo);
            p.commands().entity(speedo).with_children(|d| {
                let n = dial_spoke(d, speed_angle(0.0, dials), 48.0, 4.0, needle_col);
                d.commands().entity(n).insert(SpeedNeedle);
                // Digital read-out at the bottom of the face.
                d.spawn(Node {
                    position_type: PositionType::Absolute,
                    top: px(122),
                    width: percent(100),
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|t| {
                    t.spawn((text("0", 22.0, white), SpeedText));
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
                d.commands().entity(n).insert(Needle);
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
                    t.spawn((text("1", 28.0, Color::srgb(1.0, 0.85, 0.2)), GearText));
                    t.spawn((text("0 rpm", 11.0, dim), RpmText));
                });
            });
        }
    }
}

fn spawn_rest(commands: &mut Commands, minimap: Option<&crate::minimap::MinimapImage>) {
    let white = Color::srgb(0.95, 0.95, 0.97);
    let dim = Color::srgb(0.7, 0.72, 0.8);
    // Bottom-centre: pedals and steering.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: px(16),
                left: percent(50),
                margin: UiRect::left(px(-120)),
                width: px(240),
                padding: UiRect::all(px(10)),
                flex_direction: FlexDirection::Column,
                row_gap: px(6),
                border_radius: BorderRadius::all(px(12)),
                ..default()
            },
            BackgroundColor(PANEL),
            HudRoot::Centre,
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

    // Bottom-right: g-g diagram, tyre loads, frame twist.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(16),
                bottom: px(16),
                padding: UiRect::all(px(10)),
                column_gap: px(14),
                border_radius: BorderRadius::all(px(12)),
                ..default()
            },
            BackgroundColor(PANEL),
            HudRoot::Gg,
        ))
        .with_children(|p| {
            // g-g: ±1.5 g, rings at 0.5 / 1.0 g.
            p.spawn(Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(4),
                ..default()
            })
            .with_children(|c| {
                c.spawn((
                    Node {
                        width: px(130),
                        height: px(130),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.10, 0.11, 0.16)),
                ))
                .with_children(|g| {
                    for (r, a) in [(1.0 / 1.5, 0.5), (0.5 / 1.5, 0.3)] {
                        let size = 130.0 * r;
                        g.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(65.0 - size * 0.5),
                                top: px(65.0 - size * 0.5),
                                width: px(size),
                                height: px(size),
                                border: UiRect::all(px(1)),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            BorderColor::all(Color::srgba(0.8, 0.85, 1.0, a)),
                        ));
                    }
                    g.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(64),
                            top: px(0),
                            width: px(1),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.25)),
                    ));
                    g.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            top: px(64),
                            left: px(0),
                            height: px(1),
                            width: percent(100),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.25)),
                    ));
                    g.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(59),
                            top: px(59),
                            width: px(12),
                            height: px(12),
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                        BackgroundColor(Color::srgb(1.0, 0.85, 0.1)),
                        GgDot,
                    ));
                });
                c.spawn(text("g-g  (accel up, right = right)", 11.0, dim));
            });
            // Tyre loads in car layout.
            p.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(4),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|c| {
                for row in [[0usize, 1], [2, 3]] {
                    c.spawn(Node {
                        column_gap: px(16),
                        ..default()
                    })
                    .with_children(|r| {
                        for i in row {
                            r.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                ..default()
                            })
                            .with_children(|cell| {
                                cell.spawn((
                                    Node {
                                        width: px(20),
                                        height: px(46),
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
                                            height: percent(30),
                                            ..default()
                                        },
                                        BackgroundColor(Color::srgb(0.2, 0.9, 0.3)),
                                        TyreBar(i),
                                    ));
                                });
                                cell.spawn(text(["FL", "FR", "RL", "RR"][i], 11.0, dim));
                            });
                        }
                    });
                }
                c.spawn((text("twist 0.00 deg", 13.0, white), TwistText));
            });
        });

    // The top bar is one column in the normal flow, so nothing in it can overlap whatever
    // the window width: the status line (left, wrapping if it must), the fps / physics
    // and road block (right, below it), the toasts (centred, below both) and the replay
    // tag. Under the fps block, out of the flow (the toasts and the timed run keep their
    // places), hang the minimap and the MCP tag.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(8),
                left: px(12),
                right: px(12),
                flex_direction: FlexDirection::Column,
                row_gap: px(4),
                ..default()
            },
            HudRoot::TopBar,
        ))
        .with_children(|bar| {
            bar.spawn((
                Node {
                    align_self: AlignSelf::FlexStart,
                    ..default()
                },
                text("", 14.0, Color::srgb(0.1, 0.12, 0.2)),
                StatusText,
            ));
            bar.spawn(Node {
                align_self: AlignSelf::FlexEnd,
                ..default()
            })
            .with_children(|r| {
                r.spawn((
                    text("fps", 14.0, Color::srgb(0.1, 0.12, 0.2)),
                    TextLayout::justify(Justify::Right),
                    FpsText,
                ));
                r.spawn(Node {
                    position_type: PositionType::Absolute,
                    top: percent(100),
                    right: px(0),
                    margin: UiRect::top(px(6)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    row_gap: px(4),
                    ..default()
                })
                .with_children(|h| {
                    if let Some(img) = minimap {
                        // (side and visibility set by `minimap::follow`)
                        h.spawn((
                            Node {
                                padding: UiRect::all(px(3)),
                                border_radius: BorderRadius::all(px(8)),
                                display: Display::None,
                                ..default()
                            },
                            BackgroundColor(PANEL),
                            crate::minimap::MinimapFrame,
                        ))
                        .with_children(|f| {
                            f.spawn((
                                Node {
                                    width: percent(100),
                                    height: percent(100),
                                    border_radius: BorderRadius::all(px(5)),
                                    ..default()
                                },
                                ImageNode::new(img.0.clone()),
                                crate::minimap::MinimapView,
                            ));
                        });
                    }
                    h.spawn((
                        Node {
                            padding: UiRect::axes(px(6), px(2)),
                            border_radius: BorderRadius::all(px(4)),
                            display: Display::None,
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.15, 0.55, 0.25)),
                        McpText,
                        children![text("MCP", 12.0, Color::WHITE)],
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
                ))
                .with_children(|t| {
                    t.spawn(text("", 16.0, Color::srgb(1.0, 0.85, 0.3)));
                });
            });
            // The timed run (circuit, yard, coast road), centred under the toasts.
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
                    RunPanel,
                ))
                .with_children(|t| {
                    t.spawn((
                        text("", 16.0, Color::srgb(0.95, 0.95, 0.97)),
                        TextLayout::justify(Justify::Center),
                        RunText,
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
                        padding: UiRect::axes(px(14), px(5)),
                        border_radius: BorderRadius::all(px(6)),
                        display: Display::None,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.75, 0.08, 0.06, 0.88)),
                    ReplayTag,
                ))
                .with_children(|t| {
                    t.spawn(text("REPLAY", 20.0, Color::WHITE));
                });
            });
        });
}

fn slip_colour(s: f32) -> Color {
    let s = s.clamp(0.0, 1.0);
    if s < 0.5 {
        let t = s / 0.5;
        Color::srgb(0.2 + 0.8 * t, 0.9, 0.3 - 0.2 * t)
    } else {
        let t = (s - 0.5) / 0.5;
        Color::srgb(1.0, 0.9 - 0.75 * t, 0.1)
    }
}

/// What the HUD shows: the live car, or the replayed snapshot while paused.
struct Shown {
    rpm: f32,
    gear: i32,
    speed_kmh: f32,
    twist: f32,
    lat_g: f32,
    long_g: f32,
    fz: [f32; 4],
    sliding: [f32; 4],
    thr: f32,
    brk: f32,
    hb: f32,
    steer: f32,
    slide: bool,
    contact: bool,
    scrape: bool,
}

impl Shown {
    fn live(s: &crate::sim::Sim) -> Shown {
        let t = s.car.telemetry();
        let vel = s.car.velocity();
        let speed_h = (vel.x * vel.x + vel.z * vel.z).sqrt() as f32;
        Shown {
            rpm: t.rpm as f32,
            gear: t.gear,
            speed_kmh: (t.speed.abs() * 3.6) as f32,
            twist: t.frame_twist_deg as f32,
            lat_g: t.lat_g as f32,
            long_g: t.long_g as f32,
            fz: t.wheels.map(|w| w.fz as f32),
            sliding: t.wheels.map(|w| w.sliding as f32),
            thr: s.controls.throttle as f32,
            brk: s.controls.brake as f32,
            hb: s.controls.handbrake as f32,
            steer: s.controls.steer as f32,
            slide: rear_sliding(crate::ffb::rear_slip(t).0, speed_h),
            contact: s.stats.active > 0,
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
            twist: c[ch::TWIST],
            lat_g: c[ch::LAT_G],
            long_g: c[ch::LONG_G],
            fz: std::array::from_fn(|i| c[ch::FZ + i]),
            sliding: std::array::from_fn(|i| c[ch::SLIDING + i]),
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

/// The end of the status line: the help key on the PC; nothing on the touch layer, where
/// the help is the menu's Help row.
pub fn help_hint(touch: bool) -> &'static str {
    if touch {
        ""
    } else {
        " | H help"
    }
}

/// A key's hint on the status line (" (L)"): on the PC only. The touch layer's controls are
/// buttons and the menu, so no keyboard letter is shown there.
pub fn key_hint(touch: bool, hint: String) -> String {
    if touch {
        String::new()
    } else {
        hint
    }
}

/// The frame-twist exaggeration and the body view on the status line: on the PC, where
/// keys set them; left out on the touch layer, which has no control for either.
pub fn flex_body(touch: bool, exaggeration: f64, body: &str) -> String {
    if touch {
        String::new()
    } else {
        format!(" | flex x{exaggeration:.0} | body {body}")
    }
}

/// The REPLAY tag (and the replayed-input panel) shows while replaying, unless the pause
/// is only the touch help picture's or the touch menu's (`ui_pause_only`,
/// `touch_menu::ui_pause_only`): no replay was asked for.
pub fn replay_tag_shows(replaying: bool, ui_pause_only: bool) -> bool {
    replaying && !ui_pause_only
}

#[allow(clippy::type_complexity)]
fn update_hud(
    sim: Res<SimRes>,
    rate: Res<PhysRate>,
    flags: Res<UiFlags>,
    view: Res<ViewSettings>,
    cam: Res<CamState>,
    wheel: Res<crate::wheel::WheelState>,
    rewind: Res<crate::telemetry::Rewind>,
    // (The touch layer's switches and its help picture's pause: not there in a bare test
    // app.)
    touch: Option<Res<crate::touch_view::TouchMode>>,
    touch_help: Option<Res<crate::touch_menu::TouchHelp>>,
    touch_menu: Option<Res<crate::touch_menu::TouchMenu>>,
    mut q_needle: Query<&mut UiTransform, (With<Needle>, Without<SpeedNeedle>)>,
    mut q_speed_needle: Query<&mut UiTransform, (With<SpeedNeedle>, Without<Needle>)>,
    mut q_text: ParamSet<(
        Query<&mut Text, With<GearText>>,
        Query<&mut Text, With<SpeedText>>,
        Query<&mut Text, With<RpmText>>,
        Query<&mut Text, With<TwistText>>,
        Query<&mut Text, With<FpsText>>,
        Query<&mut Text, With<StatusText>>,
        Query<&mut Text, Without<ReplayTag>>,
    )>,
    mut q_nodes: ParamSet<(
        Query<&mut Node, With<GgDot>>,
        Query<(&TyreBar, &mut Node, &mut BackgroundColor)>,
        Query<(&PedalBar, &mut Node)>,
        Query<&mut Node, With<SteerBar>>,
        Query<(&mut Node, &Children), With<ReplayTag>>,
    )>,
) {
    let _t = crate::bench::timer(crate::bench::Slot::Hud);
    let on_touch = touch.as_ref().is_some_and(|t| t.enabled);
    let overlay = touch.as_ref().is_some_and(|t| t.visible);
    let s = &sim.0;
    let v = match rewind.shown() {
        Some(r) => Shown::replay(r),
        None => Shown::live(s),
    };
    let dials = s.kind.dials();
    for mut tr in &mut q_needle {
        tr.rotation = Rot2::degrees(rpm_angle(v.rpm, &dials));
    }
    for mut tr in &mut q_speed_needle {
        tr.rotation = Rot2::degrees(speed_angle(v.speed_kmh, &dials));
    }
    let gear = match v.gear {
        -1 => "R".to_string(),
        0 => "N".to_string(),
        g => g.to_string(),
    };
    for mut x in &mut q_text.p0() {
        x.0 = gear.clone();
    }
    for mut x in &mut q_text.p1() {
        x.0 = format!("{:.0}", v.speed_kmh);
    }
    for mut x in &mut q_text.p2() {
        x.0 = format!("{:>4.0} rpm", v.rpm);
    }
    for mut x in &mut q_text.p3() {
        x.0 = format!("frame twist {:+.3} deg", v.twist);
    }
    for mut x in &mut q_text.p4() {
        x.0 = format!(
            "{:.0} fps | physics {:.0} Hz ({:.2}x real time)",
            rate.fps,
            rate.hz,
            rate.hz / 1000.0
        );
        // Road scenes: the scene, where the car is and what lies ahead (the HUD font has
        // ASCII only).
        if let Some(r) = s.route_readout() {
            // (Cut short with an ellipsis so it stays on one line in a narrow window.)
            let mut line = format!("{} | {}", ascii(s.scene.key()), ascii(&r));
            if line.len() > 72 {
                line.truncate(69);
                line.push_str("...");
            }
            x.0 = format!("{}\n{line}", x.0);
        }
    }
    for mut x in &mut q_text.p5() {
        x.0 = format!(
            "{}{}{}{} | cam {}{} | input {}, aids {}{}{}{}{}{}",
            s.car.params().engine.name,
            // (The engine key only where there is a swap; the 4x4 lever where there is one.)
            if s.kind.engine_swap() {
                key_hint(on_touch, wheel.keys.hint(crate::keymap::Action::Engine))
            } else {
                String::new()
            },
            if s.kind.has_transfer() {
                format!(
                    " | 4x4 {}{}",
                    if s.car.transfer_engaged() { "in" } else { "out" },
                    key_hint(on_touch, wheel.keys.hint(crate::keymap::Action::Transfer))
                )
            } else {
                String::new()
            },
            // (A roof that opens: the fabric roof on the city car.)
            if let Some(open) = crate::cars::options::roof_open(s.kind) {
                format!(
                    " | roof {}{}",
                    if open { "open" } else { "closed" },
                    key_hint(on_touch, wheel.keys.hint(crate::keymap::Action::Sunroof))
                )
            } else {
                String::new()
            },
            cam.mode.label(),
            flex_body(on_touch, view.exaggeration(), view.body_mode.label()),
            format!(
                "{}{}",
                input_label(&wheel.active, on_touch, overlay),
                wheel.ffb_label
            ),
            if wheel.active.starts_with("wheel") {
                "n/a"
            } else if s.shaper.traction_aid {
                "on"
            } else {
                "off"
            },
            // Paused = replaying: the REPLAY tag says it.
            if flags.paused && !rewind.active {
                " | PAUSED"
            } else {
                ""
            },
            if v.contact { " | CONTACT" } else { "" },
            if v.scrape { " | SCRAPE" } else { "" },
            if v.slide { " | SLIDE" } else { "" },
            help_hint(on_touch),
        );
    }
    for mut n in &mut q_nodes.p0() {
        let gx = (v.lat_g / 1.5).clamp(-1.0, 1.0);
        let gy = (v.long_g / 1.5).clamp(-1.0, 1.0);
        n.left = px(59.0 + gx * 65.0);
        n.top = px(59.0 - gy * 65.0);
    }
    for (b, mut n, mut c) in &mut q_nodes.p1() {
        n.height = percent((v.fz[b.0] / 4500.0 * 100.0).clamp(0.0, 100.0));
        c.0 = slip_colour(v.sliding[b.0]);
    }
    for (k, mut n) in &mut q_nodes.p2() {
        let x = match k {
            PedalBar::Throttle => v.thr,
            PedalBar::Brake => v.brk,
            PedalBar::Handbrake => v.hb,
        };
        n.height = percent(x * 100.0);
    }
    for mut n in &mut q_nodes.p3() {
        let st = v.steer;
        n.width = percent(st.abs() * 50.0);
        n.left = percent(if st < 0.0 { 50.0 + st * 50.0 } else { 50.0 });
    }
    let pause_only = crate::touch_menu::ui_pause_only(touch_help.as_deref(), touch_menu.as_deref());
    let tag = replay_tag_shows(rewind.active, pause_only).then(|| {
        replay_tag(
            rewind.cursor_rel(),
            rewind.head.speed(),
            rewind.head.playing,
        )
    });
    let mut tag_child = None;
    for (mut n, children) in &mut q_nodes.p4() {
        n.display = if tag.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        tag_child = children.first().copied();
    }
    if let (Some(tag), Some(c)) = (tag, tag_child) {
        if let Ok(mut x) = q_text.p6().get_mut(c) {
            if x.0 != tag {
                x.0 = tag;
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
    ui: Res<crate::control::ControlUi>,
    sim: Res<SimRes>,
    time: Res<Time>,
    rewind: Res<crate::telemetry::Rewind>,
    mut refusal: Local<RefusalShown>,
    wheel: Res<crate::wheel::WheelState>,
    mut q_toast: Query<(&mut Node, &Children), (With<ToastText>, Without<McpText>)>,
    mut q_mcp: Query<(&mut Node, &Children), (With<McpText>, Without<ToastText>)>,
    mut q_text: Query<&mut Text>,
) {
    let _t = crate::bench::timer(crate::bench::Slot::Hud);
    for (mut node, children) in &mut q_toast {
        // A physics fault stays on screen until the car is reset.
        // (With the reset key bound now.)
        let fault =
            sim.0
                .fault_message()
                .map(|f| match wheel.keys.first(crate::keymap::Action::Reset) {
                    Some(k) => format!("{f} - press {k} to reset"),
                    None => format!("{f} - reset the car (gamepad Back)"),
                });
        // A gearbox without synchromesh: the change in progress, a refused one for a
        // moment (live only: neither is recorded).
        let gb = sim.0.car.gearbox();
        let refused = refusal.update(
            time.elapsed_secs_f64(),
            gb.refusals,
            sim.0.car.telemetry().shift_refusal,
        );
        let live = rewind.shown().is_none();
        let shift = if live { shift_note(&sim.0.car) } else { None };
        let refused = if live { refused } else { None };
        node.display = if ui.toasts.is_empty() && fault.is_none() && shift.is_none() && refused.is_none() {
            Display::None
        } else {
            Display::Flex
        };
        let msg = fault
            .as_deref()
            .into_iter()
            .chain(refused)
            .chain(shift.as_deref())
            .chain(ui.toasts.iter().map(|(m, _)| m.as_str()))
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
        use crate::shaping::RawInput;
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
                sim.queue_shift(true);
            }
            sim.tick(&go);
            assert_eq!(shift_note(&sim.car), None);
        }
        sim.set_car(CarKind::CityCar);
        while sim.car.telemetry().rpm < 4000.0 {
            sim.tick(&go);
            assert_eq!(shift_note(&sim.car), None, "in gear: nothing to say");
        }
        sim.queue_shift(true);
        let mut notes: Vec<String> = Vec::new();
        let mut ticks = 0;
        loop {
            sim.tick(&go);
            ticks += 1;
            match (sim.car.gearbox().phase, shift_note(&sim.car)) {
                (ShiftPhase::Dog { .. }, Some(n)) => {
                    assert!(n.starts_with("SHIFT 1 > 2: "), "{n}");
                    let stage = n.split("  ").next().unwrap().to_string();
                    if notes.last() != Some(&stage) {
                        notes.push(stage);
                    }
                }
                (ShiftPhase::Dog { .. }, None) => panic!("a change in progress not shown"),
                _ if sim.car.gearbox().gear == 2 => break,
                _ => {}
            }
            assert!(ticks < 6000, "the change did not finish");
        }
        let secs = ticks as f64 * crate::sim::DT;
        assert!((1.0..2.5).contains(&secs), "an assisted change up took {secs:.2} s");
        assert!(notes.len() >= 4, "stages shown: {notes:?}");
        assert!(notes[0].ends_with("clutch in") && notes[1].ends_with("revs falling"), "{notes:?}");
        // A second press while it works is ignored (the lever is busy).
        while sim.car.telemetry().rpm < 3700.0 {
            sim.tick(&go);
        }
        // Down to first at this speed would over-rev: refused, shown, then gone.
        let mut shown = RefusalShown::default();
        let code = |s: &crate::sim::Sim| s.car.telemetry().shift_refusal;
        assert_eq!(shown.update(0.0, sim.car.gearbox().refusals, code(&sim)), None);
        sim.queue_shift(false);
        for _ in 0..200 {
            sim.tick(&go);
        }
        assert_eq!((sim.car.gearbox().gear, code(&sim)), (2, 1));
        let note = shown.update(10.0, sim.car.gearbox().refusals, code(&sim));
        assert_eq!(note, refusal_note(1));
        assert!(note.unwrap().contains("over-rev"));
        assert_eq!(shown.update(10.0 + REFUSAL_SHOWN - 0.1, sim.car.gearbox().refusals, code(&sim)), note);
        assert_eq!(shown.update(10.0 + REFUSAL_SHOWN + 0.1, sim.car.gearbox().refusals, code(&sim)), None);
        // (A refusal already there when the HUD first looks is not news.)
        assert_eq!(RefusalShown::default().update(0.0, sim.car.gearbox().refusals, code(&sim)), None);
        assert!(refusal_note(2).unwrap().contains("other way") && refusal_note(0).is_none());
        // By hand: a press takes the lever out of gear; the speeds are not matched, so
        // it comes to rest in neutral, and the HUD says what the gears either side need.
        sim.set_shift_assist(false);
        sim.queue_shift(true);
        let mut pushed = false;
        for _ in 0..1500 {
            sim.tick(&go);
            if let Some(n) = shift_note(&sim.car) {
                pushed |= n.contains("pushing the lever");
            }
        }
        assert!(pushed, "the push was not shown");
        let n = shift_note(&sim.car).expect("held in neutral");
        assert!(n.starts_with("NEUTRAL  gearbox input ") && n.contains("3 needs ") && n.contains("1 needs "), "{n}");
        assert!(matches!(sim.car.gearbox().phase, ShiftPhase::NeutralHeld { from: 2 }));
        // As a keyboard or pad player does it (no clutch pedal: the clutch stays in while
        // the lever is in neutral): off the throttle until the gearbox input has fallen to
        // what third needs, then the lever again, and it goes in without a refusal.
        let lift = RawInput { throttle: 0.0, ..go };
        let needs = |sim: &crate::sim::Sim| {
            let t = sim.car.telemetry();
            0.5 * (t.wheels[2].spin_speed + t.wheels[3].spin_speed) * sim.car.params().driveline.overall_ratio(3).unwrap() * 60.0 / std::f64::consts::TAU
        };
        let mut waited = 0;
        while sim.car.telemetry().gearbox_input_rpm > needs(&sim) + 40.0 {
            sim.tick(&lift);
            waited += 1;
            assert!(waited < 8000, "the input never fell to third's speed ({:.0} rpm, needs {:.0})", sim.car.telemetry().gearbox_input_rpm, needs(&sim));
        }
        sim.queue_shift(true);
        for _ in 0..1500 {
            sim.tick(&lift);
        }
        assert_eq!(sim.car.gearbox().gear, 3, "by hand, revs matched: {:?}", sim.car.gearbox().phase);
        assert_eq!(shift_note(&sim.car), None);
    }

    #[test]
    fn replay_tag_text() {
        assert_eq!(replay_tag(-12.34, 0.5, true), "REPLAY  -12.3 s  0.5x");
        assert_eq!(replay_tag(0.0, 1.0, false), "REPLAY  0.0 s  1x  paused");
        assert_eq!(replay_tag(-2.0, 0.25, true), "REPLAY  -2.0 s  0.25x");
    }

    #[test]
    fn status_line_input_on_the_pc_is_unchanged() {
        for a in ["keyboard", "pad", "touch", "wheel (G29)"] {
            for overlay in [false, true] {
                assert_eq!(input_label(a, false, overlay), a);
            }
        }
        assert_eq!(help_hint(false), " | H help");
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
        assert_eq!(help_hint(true), "", "no H key on the touch layer");
    }

    #[test]
    fn status_line_keys_and_flex_on_the_pc_are_unchanged() {
        assert_eq!(key_hint(false, " (L)".into()), " (L)");
        assert_eq!(key_hint(false, String::new()), "");
        assert_eq!(flex_body(false, 25.0, "solid"), " | flex x25 | body solid");
        assert_eq!(flex_body(false, 1.4, "frame"), " | flex x1 | body frame");
    }

    #[test]
    fn status_line_on_the_touch_layer_has_no_keys_and_no_flex() {
        // (No keyboard letters there; no control for the twist view or the body view.)
        assert_eq!(key_hint(true, " (L)".into()), "");
        assert_eq!(key_hint(true, " (J)".into()), "");
        assert_eq!(flex_body(true, 25.0, "solid"), "");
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
