//! The gamepad's page in the drawer's Controller tab: its thirteen figures (`figures::CONTROLLER`)
//! as sliders beside the curves they make, each with a dot where the stick, the triggers and the
//! car's speed are now. The curves are the driving laws themselves (`shaping::gamepad`), so
//! what is drawn is what is driven. A change goes into the hands at once and is saved as every
//! figure's is (`drawer::figure_group`).

use crate::controls::figures::{find, FigureGroup, CONTROLLER};
use crate::controls::settings::Settings;
use crate::controls::shaping::{brake_pedal, Aids, WHOLE_GIVES_AIDS};
use crate::controls::{Function, Grip};
use crate::drawer::{ACCENT, DIM, TEXT, WIDGET, YELLOW};
use crate::sim::Sim;
use crate::wheel::WheelState;
use bevy_egui::egui;

/// The drawer's width with the page: two blocks beside each other, their labels with room.
pub const WIDTH: f32 = 700.0;
const GAP: f32 = 14.0;
const PLOT: f32 = 106.0;
const SLIDER: f32 = 60.0;
/// The end of the speed plot [% of the car's top speed]: the most `steering.from` may be.
const FASTEST: f64 = 120.0;
/// The room under and beside a plot for the names of its axes.
const AXIS: f32 = 14.0;

fn small(t: impl Into<String>) -> egui::RichText {
    egui::RichText::new(t).size(12.0)
}

/// Whether the Controller tab shows the page: while a gamepad is chosen among its devices, or
/// nothing is.
pub fn shown(w: &WheelState) -> bool {
    let chosen = w.ui_device.and_then(|e| w.device(e));
    chosen.is_none_or(|d| w.shows_the_pad_map(&d.name))
}

/// A figure's name on the page, where one of the two steering curves is shown at a time.
fn on_page(label: &str) -> &str {
    label.split(',').next().unwrap_or(label)
}

/// What the page is drawn from, and what was done on it.
struct Page<'a> {
    set: &'a mut Settings,
    /// The figure under the pointer, told in the drawer's footer.
    hovered: Option<usize>,
    changed: Option<Result<(), String>>,
}

/// What the page gives back to the drawer.
pub struct Done {
    pub hovered: Option<(&'static dyn FigureGroup, usize)>,
    /// A change that was made, or why it was not taken.
    pub changed: Option<Result<(), String>>,
    /// The reset was pressed.
    pub reset: bool,
}

impl Page<'_> {
    fn change(&mut self, i: usize, x: f64) {
        self.changed = Some(CONTROLLER.set(self.set, &[(i, x.round())]));
    }

    /// The slider of the figure `path`, its value box and its name on the page.
    fn slider(&mut self, ui: &mut egui::Ui, path: &str) {
        let (_, i) = find(&format!("controller.{path}")).expect("a figure of the page");
        let row = CONTROLLER.rows()[i];
        let (mut x, game) = (CONTROLLER.value(self.set, i), CONTROLLER.game_value(i));
        let label = small(on_page(row.label)).color(if x == game { TEXT } else { YELLOW });
        ui.spacing_mut().slider_width = SLIDER;
        ui.spacing_mut().interact_size.x = 68.0;
        // (Shown to a tenth and set to whole ones; a value set elsewhere is not rounded by drawing
        // it.)
        let slider = egui::Slider::new(&mut x, row.min..=row.max)
            .custom_formatter(|x, _| format!("{}", (10.0 * x).round() / 10.0))
            .suffix(format!(" {}", row.unit))
            .text(label);
        let r = ui.add(slider);
        if r.changed() {
            self.change(i, x);
        }
        if r.hovered() {
            self.hovered = Some(i);
        }
        r.on_hover_text(format!("the game's: {game} {}", row.unit));
    }
}

/// A plot of `curve` over 0..1, both ways, with a dot at `now`: `axes` what lies along the bottom
/// and what goes up the side, `straight` a faint straight line to compare with.
fn plot(
    ui: &mut egui::Ui,
    axes: [&str; 2],
    curve: impl Fn(f64) -> f64,
    now: Option<f64>,
    straight: bool,
) {
    let room = egui::Vec2::splat(PLOT + AXIS);
    let (all, _) = ui.allocate_exact_size(room, egui::Sense::hover());
    let p = ui.painter_at(all);
    let rect = egui::Rect::from_min_size(
        all.left_top() + egui::vec2(AXIS, 0.0),
        egui::Vec2::splat(PLOT),
    );
    let name = |t: &str| p.layout_no_wrap(t.into(), egui::FontId::proportional(11.0), DIM);
    let [along, up] = axes.map(name);
    let at = egui::pos2(rect.center().x - 0.5 * along.size().x, rect.bottom() + 1.0);
    p.galley(at, along, DIM);
    // (Turned to read upwards: it starts at its lower left.)
    let at = egui::pos2(all.left(), rect.center().y + 0.5 * up.size().x);
    p.add(egui::epaint::TextShape::new(at, up, DIM).with_angle(-std::f32::consts::FRAC_PI_2));
    p.rect_filled(rect, 3.0, egui::Color32::from_gray(24));
    let r = rect.shrink(6.0);
    let at = |x: f64, y: f64| {
        let (x, y) = (x.clamp(0.0, 1.0) as f32, y.clamp(0.0, 1.0) as f32);
        egui::pos2(r.left() + x * r.width(), r.bottom() - y * r.height())
    };
    let line = |a, b, grey: u8| {
        let stroke = egui::Stroke::new(1.0, egui::Color32::from_gray(grey));
        p.line_segment([a, b], stroke);
    };
    for t in [0.25, 0.5, 0.75] {
        line(at(t, 0.0), at(t, 1.0), 44);
        line(at(0.0, t), at(1.0, t), 44);
    }
    line(at(0.0, 0.0), at(1.0, 0.0), 110);
    line(at(0.0, 0.0), at(0.0, 1.0), 110);
    if straight {
        line(at(0.0, 0.0), at(1.0, 1.0), 70);
    }
    let points = (0..=100).map(|i| f64::from(i) / 100.0);
    let points = points.map(|x| at(x, curve(x))).collect();
    p.add(egui::Shape::line(points, egui::Stroke::new(2.0, ACCENT)));
    if let Some(x) = now {
        let q = at(x, curve(x));
        let guide = egui::Stroke::new(1.0, YELLOW.gamma_multiply(0.3));
        p.line_segment([at(x, 0.0), q], guide);
        p.line_segment([at(0.0, curve(x)), q], guide);
        p.circle_filled(q, 4.0, YELLOW);
    }
}

/// A block of the page: its title, its plot, and its sliders and words beside it.
fn block(
    ui: &mut egui::Ui,
    title: &str,
    draw: impl FnOnce(&mut egui::Ui),
    beside: impl FnOnce(&mut egui::Ui),
) {
    ui.vertical(|ui| {
        ui.set_width(0.5 * (WIDTH - 20.0 - GAP));
        ui.label(egui::RichText::new(title).size(13.0));
        ui.horizontal_top(|ui| {
            draw(ui);
            ui.add_space(4.0);
            ui.vertical(beside);
        });
    });
}

/// Two blocks, beside each other where the drawer is wide enough.
fn pair(ui: &mut egui::Ui, a: impl FnOnce(&mut egui::Ui), b: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(6.0);
    if ui.available_width() < WIDTH - 30.0 {
        a(ui);
        b(ui);
        return;
    }
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            a(ui)
        });
        ui.add_space(GAP);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            b(ui)
        });
    });
}

/// The page. A change is in the hands of every car at once; the reset is the drawer's to do.
pub fn page(ui: &mut egui::Ui, w: &WheelState, sim: &mut Sim) -> Done {
    let before = *sim.cars[0].controller.hands().settings();
    let mut set = before;
    let on = sim.aids.traction;
    let mut reset = false;
    ui.horizontal(|ui| {
        let keys = w.keys.hint(Function::InputAids);
        let text = egui::RichText::new(format!("driving aids{keys}")).size(13.0);
        ui.checkbox(&mut sim.aids.traction, text);
        ui.add_space(24.0);
        let button = egui::Button::new(small("reset to defaults")).fill(WIDGET);
        // (Also with the game's values in use: the file may be one that was refused.)
        reset = ui
            .add(button)
            .on_hover_text("your file is kept beside, under another name")
            .clicked();
    });
    ui.label(
        small(match on {
            true => "on: steering and brake go by the grip",
            false => "off: steering goes by your speed, brakes by you",
        })
        .color(DIM),
    );

    let aids = Aids { traction: on };
    let k = set.controller;
    let speed = sim.cars[0].car.telemetry().speed.abs();
    let kmh = 3.6 * speed;
    let top = sim.cars[0].kind.game().top_speed();
    let of_top = 100.0 * speed / top;
    let at = |i: usize| w.live_pad.map(|x| x[i].abs());
    let percent = |x: f64| (100.0 * x).round();
    let said = |ui: &mut egui::Ui, t: String| {
        ui.label(small(t).color(YELLOW));
    };
    let page = std::cell::RefCell::new(Page {
        set: &mut set,
        hovered: None,
        changed: None,
    });
    let slider = |ui: &mut egui::Ui, path: &str| page.borrow_mut().slider(ui, path);

    let halves = |f: &dyn Fn(f64) -> f64| {
        format!("half = {} %, 3/4 = {} %", percent(f(0.5)), percent(f(0.75)))
    };
    let steer = k.stick.power(aids);
    pair(
        ui,
        |ui| {
            let curve = |x| k.stick.travel(x).powf(steer);
            block(
                ui,
                "Steering",
                |ui| plot(ui, ["stick", "steering"], curve, at(0), true),
                |ui| {
                    slider(ui, "steering.starts_at");
                    slider(
                        ui,
                        if on {
                            "steering.curve_aids"
                        } else {
                            "steering.curve"
                        },
                    );
                    said(ui, halves(&|x: f64| x.powf(steer)));
                    said(
                        ui,
                        match on {
                            true => "whole stick = the best\ncornering of this car".into(),
                            false => format!(
                                "whole stick, now at\n{kmh:.0} km/h: {:.0} % of the lock",
                                k.stick.share_at(of_top)
                            ),
                        },
                    );
                },
            );
        },
        |ui| {
            // (With the aids on they are seen and not in use.)
            let title = if on {
                "Limit steering at higher speeds, aids off"
            } else {
                "Limit steering at higher speeds"
            };
            let share = |x: f64| k.stick.share_at(x * FASTEST) / 100.0;
            let now = Some(of_top / FASTEST);
            let draw = |ui: &mut egui::Ui| {
                let axes = ["% of top speed", "steering"];
                ui.add_enabled_ui(!on, |ui| plot(ui, axes, share, now, false));
            };
            block(ui, title, draw, |ui| {
                ui.add_enabled_ui(!on, |ui| {
                    for of in ["most", "up_to", "least", "from"] {
                        slider(ui, &format!("steering.{of}"));
                    }
                });
                said(
                    ui,
                    match on {
                        true => "with the aids on\nthe grip decides".into(),
                        false => format!("100 % = {:.0} km/h,\nthis car's top speed", 3.6 * top),
                    },
                );
            });
        },
    );
    pair(
        ui,
        |ui| {
            let t = &k.throttle;
            let pedal = |x| t.of_max(t.curved(t.travel(x)));
            block(
                ui,
                "Throttle",
                |ui| plot(ui, ["trigger", "throttle"], pedal, at(1), true),
                |ui| {
                    for of in ["starts_at", "curve", "max"] {
                        slider(ui, &format!("throttle.{of}"));
                    }
                    said(ui, halves(&|x| t.of_max(t.curved(x))));
                },
            );
        },
        |ui| {
            // (With the aids the plot's top is the whole trigger's pedal, whatever the grip.)
            let grip = Grip {
                second_lock: 1.0 / WHOLE_GIVES_AIDS,
                ..Default::default()
            };
            let t = &k.brake;
            let pedal = |x| brake_pedal(t.travel(x), on, &grip, t);
            block(
                ui,
                "Brake",
                |ui| plot(ui, ["trigger", "brake"], pedal, at(2), true),
                |ui| {
                    for of in ["starts_at", "curve", "max"] {
                        slider(ui, &format!("brake.{of}"));
                    }
                    said(ui, halves(&|x| t.of_max(t.curved(x))));
                    if on {
                        let may = "100 % = one wheel may lock\nin a bend a light one too";
                        said(ui, may.into());
                    }
                },
            );
        },
    );
    ui.add_space(6.0);
    let (with, without) = (k.stick.curve_aids, k.stick.curve);
    ui.label(
        small(format!(
            "curve: what half the travel gives; 50 % is a straight line. The steering keeps two: \
         {with:.0} % with the aids on, {without:.0} % with them off. Everything else is shared."
        ))
        .color(DIM),
    );
    ui.label(
        small(
            "Saved in controls/controller.json. A finger on the touch screen drives on these values too, but for the starts and the throttle's curve; the \
         keyboard and the wheel have their own.",
        )
        .color(DIM),
    );

    let Page {
        hovered, changed, ..
    } = page.into_inner();
    if set != before {
        sim.set_settings(set);
    }
    let group: &'static dyn FigureGroup = &CONTROLLER;
    Done {
        hovered: hovered.map(|i| (group, i)),
        changed,
        reset,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every figure of the page is drawn, with the aids on or off, whatever it is set to; drawing
    /// changes none.
    #[test]
    fn the_page_shows_every_figure_and_changes_none() {
        let mut sim = Sim::new();
        let mut set = Settings::fixture();
        for (name, x) in [
            ("steering.from", 71.23456),
            ("throttle.max", 66.6),
            ("brake.curve", 33.3),
        ] {
            let (g, i) = find(&format!("controller.{name}")).unwrap();
            g.set(&mut set, &[(i, x)]).unwrap();
        }
        sim.set_settings(set);
        let w = WheelState::load(std::env::temp_dir().join("m7-gamepad-page-test-none.json"));
        assert!(shown(&w));
        let ctx = egui::Context::default();
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 900.0),
            )),
            ..Default::default()
        };
        for on in [false, true] {
            sim.aids.traction = on;
            let mut words = Vec::new();
            for _ in 0..3 {
                let out = ctx.run_ui(input(), |ui| {
                    let done = page(ui, &w, &mut sim);
                    assert!(done.hovered.is_none() && done.changed.is_none() && !done.reset);
                });
                words = out
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                        _ => None,
                    })
                    .collect();
            }
            // (One of the two steering curves at a time.)
            let labels = CONTROLLER.rows().into_iter().map(|r| on_page(r.label));
            let mut labels: Vec<_> = labels.collect();
            labels.remove(1);
            labels.sort();
            let mut there: Vec<_> = words.iter().map(String::as_str).collect();
            there.retain(|t| labels.contains(t));
            there.sort();
            assert_eq!(there, labels, "{words:?}");
            assert_eq!(sim.aids.traction, on);
        }
        assert_eq!(sim.cars[0].controller.hands().settings(), &set);
    }

    /// A change is a whole number; one past the other speed is not taken, and the next one that is
    /// clears the reason.
    #[test]
    fn a_change_past_the_other_speed_is_not_taken() {
        let mut set = Settings::fixture();
        let mut page = Page {
            set: &mut set,
            hovered: None,
            changed: None,
        };
        let at = |name: &str| find(&format!("controller.steering.{name}")).unwrap().1;
        page.change(at("up_to"), 89.6);
        assert_eq!(page.changed, Some(Ok(())));
        page.change(at("from"), 80.0);
        assert!(page.changed.as_ref().unwrap().is_err());
        page.change(at("from"), 115.0);
        assert_eq!(page.changed, Some(Ok(())));
        let value = |name| CONTROLLER.value(&set, at(name)).round();
        assert_eq!((value("up_to"), value("from")), (90.0, 115.0));
    }
}
