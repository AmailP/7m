//! A developer option: a "Try this" card over the game at a normal start, with a few short
//! lines from whoever opened the game (what to look at, which keys). `--try-card FILE`
//! reads them from a text file (first line the subtitle, then the lines); `--try "line;
//! line"` gives them on the command line. The card sits in the bottom right corner, above
//! the clock and inclinometer (`Place`), clear of the road. It is the QR card's frame
//! (`qr::card_frame`) and goes the same way: a click on it. Enter and Esc also end it
//! (Esc does not quit the game while the card shows). It is never drawn in `--screenshot`,
//! `--shots` or `--bench` runs unless `--try-card-shot` asks, and `--selftest` never opens
//! the game.

use crate::controls::Function;
use crate::controls::keymap::fixed_first;
use crate::panel_keys::fixed_typed;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};

/// Most lines the card shows.
pub const MAX_LINES: usize = 8;
/// Longest line kept [characters]; a longer one is cut.
const MAX_CHARS: usize = 120;

/// The card's text, and whether it shows.
#[derive(Resource, Default, Debug, PartialEq)]
pub struct TryCard {
    /// Under the title ("Try this"), if the file gave one.
    pub subtitle: String,
    pub lines: Vec<String>,
    pub shown: bool,
}

pub fn tidy(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.chars().take(MAX_CHARS).collect())
}

/// A card file: the first non-empty line is the subtitle, the next ones (up to
/// `MAX_LINES`) the lines; empty lines are skipped.
pub fn parse_file(text: &str) -> (String, Vec<String>) {
    let mut it = text.lines().filter_map(tidy);
    let subtitle = it.next().unwrap_or_default();
    (subtitle, it.take(MAX_LINES).collect())
}

/// `--try "a; b; c"`: the lines, split at semicolons.
pub fn parse_inline(text: &str) -> Vec<String> {
    text.split(';').filter_map(tidy).take(MAX_LINES).collect()
}

impl TryCard {
    /// The card of a run: the file's, then the command line's lines, up to `MAX_LINES`;
    /// shown only when `show` (a normal start) and there is something to say.
    pub fn build(file: Option<&str>, inline: Option<&str>, show: bool) -> TryCard {
        let (subtitle, mut lines) = file.map(parse_file).unwrap_or_default();
        lines.extend(inline.map(parse_inline).unwrap_or_default());
        lines.truncate(MAX_LINES);
        let shown = show && !(lines.is_empty() && subtitle.is_empty());
        TryCard { subtitle, lines, shown }
    }
}

/// Draws the card until a click, Enter or Esc. (Runs in egui's pass, after the frame's
/// input system, which therefore still sees the card showing on the frame Esc ends it.)
pub fn card_ui(
    mut contexts: EguiContexts,
    mut card: ResMut<TryCard>,
    capture: Res<crate::UiCapture>,
    // (Absent where only this card is built.)
    plots: Option<Res<crate::telemetry::Panel>>,
    touch: Option<Res<crate::touch_view::TouchMode>>,
) -> Result {
    if !card.shown {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?.clone();
    let place = Place::on(
        ctx.content_rect().size(),
        plots.map_or(0.0, |p| p.height),
        touch.is_some_and(|t| t.enabled),
    );
    let (_, clicked) = show(&ctx, &card, &place);
    // (Not while a text field or the Keyboard tab has the keyboard: those keys are theirs.
    // Touches on the card also reach the touch controls under it: not handled.)
    let key = !capture.keyboard
        && ctx.input(|i| fixed_typed(i, Function::Accept) || fixed_typed(i, Function::Back));
    if clicked || key {
        card.shown = false;
    }
    Ok(())
}

/// The card's width, frame included [px]: about 36 characters of its lines to a row. A
/// choice: narrower than the clock and inclinometer panel it sits above.
const WIDTH: f32 = 300.0;
/// Its gap to the HUD part it sits beside [px].
const GAP: f32 = 8.0;

/// Where the card sits and how wide it is: the one place its position and size come from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// The screen's corner or edge it is anchored to, and its offset from there [px].
    pub anchor: egui::Align2,
    pub offset: [f32; 2],
    /// Its width, frame included [px]; its text wraps inside. Its height is its text's.
    pub width: f32,
}

impl Place {
    /// On a `screen` [px] whose telemetry panel is `panel_h` high (0 when closed; the
    /// HUD is laid out above it): in the bottom right corner, its right edge on the
    /// clock and inclinometer panel's (`hud::MARGIN`) and its bottom edge just above
    /// that panel and the clock's hint (`hud::instruments_clear`), growing upwards
    /// towards the minimap. Clear of the road ahead, of the tuning page's card (top
    /// left), the dials (bottom left), the pedals (bottom centre), the top bar, the
    /// toasts and the timed run's readout (top centre). On the touch layer, whose pedal
    /// column has that corner and which hides the clock, it stays where it was: top
    /// centre, under the HUD's first rows.
    ///
    /// Its height is not limited. A subtitle and eight lines of one row each (about 36
    /// characters) make it 234 px high, which fits between the clock and the minimap
    /// from a window about 840 px high (900: 65 px to spare under the top right column
    /// at its tallest). Lines that wrap, or a lower window, take it up over the minimap
    /// and the fps block: keep the lines short.
    pub fn on(screen: egui::Vec2, panel_h: f32, touch: bool) -> Place {
        let width = WIDTH.min(screen.x - 2.0 * crate::hud::MARGIN);
        if touch {
            return Place {
                anchor: egui::Align2::CENTER_TOP,
                offset: [0.0, crate::qr::CARD_TOP],
                width,
            };
        }
        Place {
            anchor: egui::Align2::RIGHT_BOTTOM,
            offset: [
                -crate::hud::MARGIN,
                -(panel_h + crate::hud::instruments_clear() + GAP),
            ],
            width,
        }
    }
}

/// One pass of the card at `place`; where it is and whether it was clicked.
pub fn show(ctx: &egui::Context, card: &TryCard, place: &Place) -> (egui::Rect, bool) {
    crate::qr::card_frame(ctx, "try_this", place.anchor, place.offset, |ui| {
        // (The frame's padding and its 1 px edge on both sides.)
        ui.set_width(place.width - 2.0 * (f32::from(crate::qr::CARD_PAD) + 1.0));
        ui.spacing_mut().item_spacing.y = 4.0;
        crate::qr::plain(
            ui,
            egui::RichText::new("TRY THIS")
                .size(12.0)
                .color(egui::Color32::from_rgb(255, 140, 13))
                .strong(),
        );
        if !card.subtitle.is_empty() {
            crate::qr::plain(
                ui,
                egui::RichText::new(&card.subtitle)
                    .size(15.0)
                    .color(egui::Color32::from_rgb(242, 242, 247))
                    .strong(),
            );
        }
        for l in &card.lines {
            crate::qr::plain(
                ui,
                egui::RichText::new(format!("•  {l}"))
                    .size(13.0)
                    .color(egui::Color32::from_rgb(220, 222, 232)),
            );
        }
        crate::qr::plain(
            ui,
            egui::RichText::new(format!(
                "Click, {} or {} to close.",
                fixed_first(Function::Accept),
                fixed_first(Function::Back)
            ))
            .size(11.0)
            .color(crate::qr::DIM_TEXT),
        );
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_gives_subtitle_then_lines() {
        let (s, l) = parse_file("\n  Brakes at the yard \n\n Press B \r\nLook left\n");
        assert_eq!(s, "Brakes at the yard");
        assert_eq!(l, ["Press B", "Look left"]);
        let many: String = (0..20).map(|i| format!("l{i}\n")).collect();
        assert_eq!(parse_file(&many).1.len(), MAX_LINES);
        assert_eq!(parse_file(""), (String::new(), vec![]));
        let long = "x".repeat(500);
        assert_eq!(parse_file(&format!("s\n{long}")).1[0].chars().count(), MAX_CHARS);
    }

    #[test]
    fn inline_splits_at_semicolons() {
        assert_eq!(parse_inline(" a; b ;; c "), ["a", "b", "c"]);
        assert!(parse_inline(" ; ").is_empty());
    }

    #[test]
    fn file_and_inline_join_and_cap() {
        let c = TryCard::build(Some("Sub\none"), Some("two; three"), true);
        assert_eq!((c.subtitle.as_str(), c.lines.len(), c.shown), ("Sub", 3, true));
        let nine = (0..9).map(|i| i.to_string()).collect::<Vec<_>>().join(";");
        assert_eq!(TryCard::build(None, Some(&nine), true).lines.len(), MAX_LINES);
        assert!(!TryCard::build(None, None, true).shown, "nothing to say");
    }

    /// Tool runs (`--screenshot`, `--shots`, `--bench`) are not "normal runs": no card.
    #[test]
    fn not_shown_in_tool_runs() {
        assert!(!TryCard::build(None, Some("a"), false).shown);
        assert!(TryCard::build(None, Some("a"), true).shown);
    }

    fn screen(w: f32, h: f32) -> egui::Rect {
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h))
    }

    /// A click on the card is sensed (Enter and Esc are read in `card_ui`).
    #[test]
    fn click_on_the_card_is_sensed() {
        let ctx = egui::Context::default();
        let card = TryCard::build(Some("S\nline"), None, true);
        let screen = screen(1600.0, 900.0);
        let place = Place::on(screen.size(), 0.0, false);
        let pass = |events: Vec<egui::Event>| {
            ctx.begin_pass(egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            });
            let r = show(&ctx, &card, &place);
            let _ = ctx.end_pass();
            r
        };
        pass(vec![]);
        let (rect, clicked) = pass(vec![]);
        assert!(!clicked);
        let at = rect.center();
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        pass(vec![egui::Event::PointerMoved(at), button(true)]);
        assert!(pass(vec![button(false)]).1);
    }

    /// The full card (a subtitle and `MAX_LINES` lines of a short sentence each) and the
    /// tuning page's card, laid out together on a screen; the telemetry panel `panel_h`
    /// high.
    fn laid_out(w: f32, h: f32, panel_h: f32) -> (egui::Rect, egui::Rect) {
        let ctx = egui::Context::default();
        let lines: String = (0..MAX_LINES)
            .map(|i| format!("Press B and watch the brake lights, {i}\n"))
            .collect();
        let card = TryCard::build(Some(&format!("Brakes at the yard\n{lines}")), None, true);
        assert_eq!(card.lines.len(), MAX_LINES);
        let urls = vec![
            "http://127.0.0.1:47777/?key=testkey12345".to_string(),
            "http://192.168.1.20:47777/?key=testkey12345".to_string(),
        ];
        let code = crate::qr::Qr::new(&urls[1]).unwrap();
        let place = Place::on(egui::vec2(w, h), panel_h, false);
        let mut out = None;
        // (Two passes: egui sizes a new area in its first.)
        for _ in 0..2 {
            ctx.begin_pass(egui::RawInput {
                screen_rect: Some(screen(w, h)),
                ..Default::default()
            });
            let qr = crate::qr::show_card(&ctx, &code, &urls, true).rect;
            out = Some((show(&ctx, &card, &place).0, qr));
            let _ = ctx.end_pass();
        }
        out.unwrap()
    }

    /// The card sits in the bottom right corner, above the clock and inclinometer panel,
    /// and overlaps nothing else on the screen, in the default window and a narrow one:
    /// not the tuning page's card (top left), not the bottom panels (dials, pedals, clock
    /// and its hint), not the top right column (status line, fps block, minimap, MCP
    /// tag), not the middle of the screen where the road, the toasts and the timed run's
    /// readout are. (Measured with egui's own fonts, not the game's: the game's card may
    /// be a few pixels taller or lower.)
    #[test]
    fn card_is_in_its_corner_clear_of_the_hud() {
        use crate::hud;
        for (w, h) in [(1600.0, 900.0), (900.0, 900.0)] {
            let (card, qr) = laid_out(w, h, 0.0);
            let at = format!("{w}x{h}: card {card:?}, tuning page {qr:?}");
            assert!((card.width() - Place::on(egui::vec2(w, h), 0.0, false).width).abs() < 0.5, "{at}");
            assert!(card.width() <= WIDTH + 0.5, "{at}");
            // The corner: its right edge on the clock panel's, its bottom above the
            // panel and the clock's hint.
            assert!((card.right() - (w - hud::MARGIN)).abs() < 0.5, "{at}");
            assert!(card.bottom() <= h - hud::instruments_clear(), "{at}");
            assert!(card.bottom() <= h - hud::MARGIN - hud::DIAL_PANEL_H, "{at}");
            // The top right column, at its tallest.
            assert!(card.top() >= hud::right_column_bottom(h), "{at}");
            // The tuning page's card.
            assert!(!card.intersects(qr), "{at}");
            assert!(card.left() > qr.right(), "{at}");
            // The middle: right of the pedals' panel (240 px wide, centred), which is
            // also right of the toasts' and the readout's middle.
            assert!(card.left() > 0.5 * w + 120.0, "{at}");
        }
    }

    /// With the telemetry panel open the HUD is laid out above it, and the card with it.
    #[test]
    fn card_rises_with_the_telemetry_panel() {
        let (shut, _) = laid_out(1600.0, 900.0, 0.0);
        let (open, _) = laid_out(1600.0, 900.0, 120.0);
        assert!((shut.bottom() - open.bottom() - 120.0).abs() < 0.5);
    }

    /// On the touch layer the card keeps its place at the top, centred; in a window
    /// narrower than the card it is as wide as the window allows.
    #[test]
    fn touch_layer_and_narrow_window() {
        let p = Place::on(egui::vec2(1194.0, 834.0), 0.0, true);
        assert_eq!((p.anchor, p.offset), (egui::Align2::CENTER_TOP, [0.0, crate::qr::CARD_TOP]));
        let p = Place::on(egui::vec2(260.0, 600.0), 0.0, false);
        assert_eq!(p.width, 260.0 - 2.0 * crate::hud::MARGIN);
    }
}
