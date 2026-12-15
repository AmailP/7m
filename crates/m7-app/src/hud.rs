//! HUD in Bevy UI: tacho with redline, speed, gear, g-g dot, tyre-load bars tinted by
//! slip, frame twist, pedal and steering bars, status line, FPS / physics-rate readout and
//! a toggleable key-help overlay.

use crate::camera::CamState;
use crate::car_view::ViewSettings;
use crate::{PhysRate, SimRes, UiFlags};
use bevy::prelude::*;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_hud).add_systems(
            Update,
            (update_hud, update_control_hud).in_set(crate::Stage::Hud),
        );
    }
}

const TACHO_MAX: f32 = 8000.0;
const REDLINE: f32 = 7300.0;
/// Underbody ground force shown as "SCRAPE" [N].
const SCRAPE_N: f64 = 150.0;
/// Speed above which a rear slide is shown as "SLIDE" [m/s] (15 km/h).
const SLIDE_SPEED: f32 = 15.0 / 3.6;

/// "SLIDE" tag: mean rear slip angle [rad] beyond `ffb::REAR_SLIDE_DEG` above 15 km/h.
pub fn rear_sliding(rear_alpha: f32, speed_h: f32) -> bool {
    speed_h > SLIDE_SPEED && rear_alpha.abs().to_degrees() > crate::ffb::REAR_SLIDE_DEG
}
const PANEL: Color = Color::srgba(0.05, 0.06, 0.10, 0.72);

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
struct HelpOverlay;
#[derive(Component)]
struct ToastText;
#[derive(Component)]
struct McpText;
#[derive(Component)]
struct ReplayTag;

pub const HELP: &str = "\
CONTROLS
Up              throttle
Down            brake
Left / Right    steer
Space           handbrake
A               shift up
E               engine: 2.0 l (180 bhp) / 1.6 l (135 bhp)
Z               shift down (1 -> N -> R)
R               reset car in place (road: nearest lane)
Backspace       back to start, reset cones
N               scene: parking lot / Castel di Tusa - Cefalu (real road, if baked)
C               camera: chase / cockpit / orbit / top-down
mouse drag, wheel  orbit camera
F               frame flex exaggeration x1 / x20 / x100
B               body: solid / translucent / frame only
T               input aids on/off (keys: throttle foot;
                pad: stick steers relative to the car's path)
M               engine sound on/off
P               pause + replay: Space play, Left/Right frame, [ ] slides, Up/Down speed
F3              telemetry plots (click/drag a plot to scrub; drag the top edge to resize)
Tab             setup drawer (mouse; also the edge handle)
F2              controller setup (bind a wheel / pedals)
K / F12         screenshot + where the view is (screenshots/ folder;
                location line copied to paste in a chat), then notes:
                click the picture to pin one, Esc when done (saved
                with the picture to 7m-notes on the Desktop)
H / F1          this help
Esc             quit
Kerbs: islands are raised 100-120 mm with square kerbs (dropped kerb at
one end of each long island); red/white strips and speed bumps are low.
Gamepad: left stick steer, RT throttle, LT brake,
B shift up, A shift down (also RB/LB), X handbrake,
Y camera, Back reset
Wheel + pedals: bind them in the Controller tab (F2); 1:1 steering, no aids
Road scene (tusa-cefalu): (c) OpenStreetMap contributors (ODbL);
Terrain: Ministero dell'Ambiente e della Sicurezza Energetica - Geoportale
Nazionale, Piano Straordinario di Telerilevamento (lidar), CC BY 4.0 (modified);
Contains modified Copernicus DEM data, (c) DLR e.V. 2010-2014 and (c) Airbus
Defence and Space GmbH 2014-2018, provided under COPERNICUS by the European Union
and ESA; colours checked against Copernicus Sentinel data 2025.
The scene files are offered under the ODbL 1.0 (SCENE-LICENCE.md)";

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
            top: Val::Px(90.0 - thick * 0.5),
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

fn rpm_angle(rpm: f32) -> f32 {
    -45.0 + 270.0 * (rpm / TACHO_MAX).clamp(0.0, 1.0)
}

fn spawn_hud(mut commands: Commands) {
    let white = Color::srgb(0.95, 0.95, 0.97);
    let dim = Color::srgb(0.7, 0.72, 0.8);

    // Bottom-left: tacho + speed + gear.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(16),
                bottom: px(16),
                padding: UiRect::all(px(10)),
                column_gap: px(14),
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(px(12)),
                ..default()
            },
            BackgroundColor(PANEL),
        ))
        .with_children(|p| {
            p.spawn((
                Node {
                    width: px(180),
                    height: px(180),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(Color::srgb(0.10, 0.11, 0.16)),
            ))
            .with_children(|d| {
                // Red zone ticks first (under the others).
                let mut r = REDLINE;
                while r <= TACHO_MAX {
                    dial_spoke(d, rpm_angle(r), 12.0, 5.0, Color::srgb(0.95, 0.15, 0.1));
                    r += 100.0;
                }
                for k in 0..=16 {
                    let rpm = k as f32 * 500.0;
                    let major = k % 2 == 0;
                    let col = if rpm >= REDLINE {
                        Color::srgb(1.0, 0.3, 0.2)
                    } else {
                        white
                    };
                    dial_spoke(
                        d,
                        rpm_angle(rpm),
                        if major { 10.0 } else { 6.0 },
                        if major { 3.0 } else { 2.0 },
                        col,
                    );
                }
                // Numbers 0..8 (x1000) placed on a ring.
                for k in 0..=8 {
                    let a = (rpm_angle(k as f32 * 1000.0) - 0.0).to_radians();
                    // Angle measured clockwise from 9 o'clock.
                    let (x, y) = (90.0 - 62.0 * a.cos(), 90.0 - 62.0 * a.sin());
                    d.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(x - 5.0),
                            top: px(y - 9.0),
                            ..default()
                        },
                        text(&format!("{k}"), 14.0, dim),
                    ));
                }
                let needle = dial_spoke(d, rpm_angle(0.0), 48.0, 4.0, Color::srgb(1.0, 0.55, 0.05));
                d.commands().entity(needle).insert(Needle);
                d.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(76),
                        top: px(70),
                        ..default()
                    },
                    text("1", 36.0, Color::srgb(1.0, 0.85, 0.2)),
                    GearText,
                ));
                d.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(62),
                        top: px(128),
                        ..default()
                    },
                    text("0 rpm", 13.0, dim),
                    RpmText,
                ));
            });
            p.spawn(Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|c| {
                c.spawn((text("0", 46.0, white), SpeedText));
                c.spawn(text("km/h", 14.0, dim));
            });
        });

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
    // and road block (right, below it), the toasts (centred, below both), the MCP tag and
    // the replay tag.
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            top: px(8),
            left: px(12),
            right: px(12),
            flex_direction: FlexDirection::Column,
            row_gap: px(4),
            ..default()
        })
        .with_children(|bar| {
            bar.spawn((
                Node {
                    align_self: AlignSelf::FlexStart,
                    ..default()
                },
                text("", 14.0, Color::srgb(0.1, 0.12, 0.2)),
                StatusText,
            ));
            bar.spawn((
                Node {
                    align_self: AlignSelf::FlexEnd,
                    ..default()
                },
                text("fps", 14.0, Color::srgb(0.1, 0.12, 0.2)),
                TextLayout::justify(Justify::Right),
                FpsText,
            ));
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
            bar.spawn((
                Node {
                    align_self: AlignSelf::FlexEnd,
                    padding: UiRect::axes(px(6), px(2)),
                    border_radius: BorderRadius::all(px(4)),
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(Color::srgb(0.15, 0.55, 0.25)),
                McpText,
                children![text("MCP", 12.0, Color::WHITE)],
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
                ))
                .with_children(|t| {
                    t.spawn(text("REPLAY", 20.0, Color::WHITE));
                });
            });
        });
    // Help overlay.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(16),
                top: px(34),
                padding: UiRect::all(px(12)),
                border_radius: BorderRadius::all(px(10)),
                ..default()
            },
            BackgroundColor(PANEL),
            HelpOverlay,
        ))
        .with_children(|p| {
            // (No quitting from a browser tab.)
            let help = if cfg!(target_arch = "wasm32") {
                HELP.replace("Esc             quit\n", "").replace(
                    "K / F12         screenshot + where the view is (screenshots/ folder;\n                location line copied to paste in a chat), then notes:\n                click the picture to pin one, Esc when done (saved\n                with the picture to 7m-notes on the Desktop)",
                    "K               where the view is (location line copied\n                to paste in a chat), then notes: click the picture\n                to pin one, Esc when done (copied with the line)",
                )
            } else {
                HELP.to_string()
            };
            p.spawn(text(&help, 14.0, Color::srgb(0.95, 0.95, 0.97)));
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

#[allow(clippy::type_complexity)]
fn update_hud(
    sim: Res<SimRes>,
    rate: Res<PhysRate>,
    flags: Res<UiFlags>,
    view: Res<ViewSettings>,
    cam: Res<CamState>,
    wheel: Res<crate::wheel::WheelState>,
    rewind: Res<crate::telemetry::Rewind>,
    mut q_needle: Query<&mut UiTransform, With<Needle>>,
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
        Query<&mut Node, With<HelpOverlay>>,
        Query<(&mut Node, &Children), With<ReplayTag>>,
    )>,
) {
    let _t = crate::bench::timer(crate::bench::Slot::Hud);
    let s = &sim.0;
    let v = match rewind.shown() {
        Some(r) => Shown::replay(r),
        None => Shown::live(s),
    };
    for mut tr in &mut q_needle {
        tr.rotation = Rot2::degrees(rpm_angle(v.rpm));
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
            "{} (E) | cam {} | flex x{:.0} | body {} | input {}, aids {}{}{}{}{} | H help",
            s.car.params().engine.name,
            cam.mode.label(),
            view.exaggeration(),
            view.body_mode.label(),
            format!("{}{}", wheel.active, wheel.ffb_label),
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
    for mut n in &mut q_nodes.p4() {
        n.display = if flags.help {
            Display::Flex
        } else {
            Display::None
        };
    }
    let tag = rewind.active.then(|| {
        replay_tag(
            rewind.cursor_rel(),
            rewind.head.speed(),
            rewind.head.playing,
        )
    });
    let mut tag_child = None;
    for (mut n, children) in &mut q_nodes.p5() {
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

fn update_control_hud(
    ui: Res<crate::control::ControlUi>,
    sim: Res<SimRes>,
    mut q_toast: Query<(&mut Node, &Children), (With<ToastText>, Without<McpText>)>,
    mut q_mcp: Query<&mut Node, (With<McpText>, Without<ToastText>)>,
    mut q_text: Query<&mut Text>,
) {
    let _t = crate::bench::timer(crate::bench::Slot::Hud);
    for (mut node, children) in &mut q_toast {
        // A physics fault stays on screen until the car is reset.
        let fault = sim.0.fault_message();
        node.display = if ui.toasts.is_empty() && fault.is_none() {
            Display::None
        } else {
            Display::Flex
        };
        let msg = fault
            .into_iter()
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
    for mut node in &mut q_mcp {
        node.display = if ui.clients > 0 {
            Display::Flex
        } else {
            Display::None
        };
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

    #[test]
    fn replay_tag_text() {
        assert_eq!(replay_tag(-12.34, 0.5, true), "REPLAY  -12.3 s  0.5x");
        assert_eq!(replay_tag(0.0, 1.0, false), "REPLAY  0.0 s  1x  paused");
        assert_eq!(replay_tag(-2.0, 0.25, true), "REPLAY  -2.0 s  0.25x");
    }
}

/// Latin letters without their accents (the HUD font is ASCII only); other characters
/// become '-'.
fn ascii(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'à' | 'á' | 'â' => 'a',
            'è' | 'é' | 'ê' => 'e',
            'ì' | 'í' | 'î' => 'i',
            'ò' | 'ó' | 'ô' => 'o',
            'ù' | 'ú' | 'û' => 'u',
            'À' | 'Á' => 'A',
            'È' | 'É' => 'E',
            c if c.is_ascii() => c,
            _ => '-',
        })
        .collect()
}
