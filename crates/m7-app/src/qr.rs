//! The tuning page's address as a QR code (`control_web`): printed on the console at start
//! and shown on a card in the game until it is clicked, so a phone can open the page by
//! scanning it instead of typing the address and its key.
//!
//! The code comes from the `qrcode` crate (no dependencies of its own with its default
//! features off): byte mode, error correction level M (15 % of the codewords can be
//! lost), the smallest version that holds the address. The tests decode its output with a
//! reader of our own, written from the QR code standard's rules (format bits, masks,
//! module order, block layout, Reed-Solomon check, fixed patterns), which also reads
//! codes made by another encoder.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use qrcode::bits::Bits;
use qrcode::{Color, EcLevel, QrCode, Version};

/// The light border every reader expects around the code, in modules (the standard's
/// quiet zone).
pub const QUIET: usize = 4;

/// A QR code's modules, without the quiet zone.
#[derive(Clone, Debug, PartialEq)]
pub struct Qr {
    /// Modules on a side.
    pub width: usize,
    /// Row by row from the top left: true for a dark module.
    dark: Vec<bool>,
}

impl Qr {
    /// `text` in byte mode at level M, in the smallest version that holds it. None if it
    /// is too long for any version (about 2300 bytes).
    pub fn new(text: &str) -> Option<Qr> {
        (1..=40).find_map(|v| {
            let mut bits = Bits::new(Version::Normal(v));
            bits.push_byte_data(text.as_bytes()).ok()?;
            bits.push_terminator(EcLevel::M).ok()?;
            let code = QrCode::with_bits(bits, EcLevel::M).ok()?;
            Some(Qr {
                width: code.width(),
                dark: code
                    .to_colors()
                    .into_iter()
                    .map(|c| c == Color::Dark)
                    .collect(),
            })
        })
    }

    /// The module at column `x`, row `y`, counted from the code's top-left corner; the
    /// quiet zone and anything beyond it are light.
    pub fn dark(&self, x: i64, y: i64) -> bool {
        let w = self.width as i64;
        (0..w).contains(&x) && (0..w).contains(&y) && self.dark[(y * w + x) as usize]
    }

    /// The code for a terminal: two module rows a character line, drawn with the upper
    /// half block, its upper half in the colour of the upper module and its lower half in
    /// the colour of the lower one, with the quiet zone around. Both colours are painted
    /// explicitly (256-colour codes 16 and 231, the black and white of the colour cube,
    /// which terminal themes leave alone, unlike the 16 basic colours), so the code reads
    /// the same on a dark or a light theme: dark modules on light, as readers expect.
    pub fn terminal(&self) -> String {
        const DARK: u8 = 16;
        const LIGHT: u8 = 231;
        let n = (self.width + 2 * QUIET) as i64;
        let q = QUIET as i64;
        let mut out = String::new();
        for row in (0..n).step_by(2) {
            let mut last = None;
            for col in 0..n {
                let top = if self.dark(col - q, row - q) {
                    DARK
                } else {
                    LIGHT
                };
                let bottom = if row + 1 < n && self.dark(col - q, row + 1 - q) {
                    DARK
                } else {
                    LIGHT
                };
                if last != Some((top, bottom)) {
                    out.push_str(&format!("\x1b[38;5;{top}m\x1b[48;5;{bottom}m"));
                    last = Some((top, bottom));
                }
                out.push('\u{2580}');
            }
            out.push_str("\x1b[0m\n");
        }
        out
    }
}

/// An address only this computer can open (`--control`, or `--control-lan` when the
/// network address was not found): a phone that scans it opens nothing. (The game writes
/// this computer's address as 127.0.0.1, `control::start_server`.)
pub fn this_computer_only(url: &str) -> bool {
    url.starts_with("http://127.0.0.1:")
}

/// What to do with the address `url`, under the code on the card and on the console:
/// `lan` whether `--control-lan` was given, `code_shown` whether a QR code goes with the
/// words (not on the console to a file or a pipe).
pub fn advice(url: &str, lan: bool, code_shown: bool) -> &'static str {
    match (this_computer_only(url), lan, code_shown) {
        (true, true, _) => {
            "No network address was found, so only a browser on this computer can open it: check the network connection and restart the game."
        }
        (true, false, _) => {
            "This computer only: open it in a browser here. For a phone or tablet, start the game with --control-lan."
        }
        (false, _, true) => {
            "Scan with a phone or tablet on the same network, or type the address in its browser."
        }
        (false, _, false) => "Type the address in the browser of a phone or tablet on the same network.",
    }
}

/// The addresses to show with their labels: this computer's first, then the network one
/// (the one the QR code holds) when there is one. (`control::start_server` lists them so.)
pub fn labelled(urls: &[String], code_shown: bool) -> Vec<(&'static str, &str)> {
    let net = urls.len() > 1;
    urls.iter()
        .enumerate()
        .map(|(i, u)| {
            // (The code holds the last address.)
            let in_code = code_shown && i + 1 == urls.len();
            let label = match (this_computer_only(u), in_code) {
                (true, true) if !net => "On this computer (in the code):",
                (true, _) => "On this computer:",
                (false, true) => "On the network (in the code):",
                (false, false) => "On the network:",
            };
            (label, u.as_str())
        })
        .collect()
}

/// The console's block at start: the addresses, key included, and the last one's code
/// with what to do with it. On a terminal the code is drawn (`Qr::terminal`); elsewhere
/// (a file, a pipe) the addresses only, without escape sequences. Each address is on a
/// line of its own with nothing before or after it, so the terminal's own link detection
/// and a double or triple click take exactly the address. `lan`: `--control-lan` was
/// given.
pub fn console_block(urls: &[String], code: Option<&Qr>, terminal: bool, lan: bool) -> String {
    let Some(last) = urls.last() else {
        return String::new();
    };
    let mut out = String::from("\nTuning page (the key is in the address)\n");
    let code = code.filter(|_| terminal);
    for (label, u) in labelled(urls, code.is_some()) {
        out += &format!("{label}\n{u}\n");
    }
    if let Some(q) = code {
        out += &q.terminal();
    }
    out += advice(last, lan, code.is_some());
    out += "\n\n";
    out
}

// ---------------------------------------------------------------------------------------
// The card on screen

/// The card's code side on screen, quiet zone included [px]. Estimate, not measured:
/// about 6 cm on a 14-inch laptop screen at its default scaling, which a phone camera
/// reads from arm's length.
const CODE_PX: f32 = 260.0;

/// Whether the card is drawn this frame: shown and not in note mode (the owner's note
/// pictures do not carry the key), with an address and its code. When not, its place is
/// cleared, so that touches there reach the touch controls again.
fn card_drawn(cui: &mut crate::control::ControlUi, frozen: bool) -> bool {
    let drawn = cui.card && !frozen && cui.code.is_some() && !cui.urls.is_empty();
    if !drawn {
        cui.card_rect = None;
    }
    drawn
}

/// With the tuning page served: its address as a QR code on a card (top left, under the
/// HUD's first row), with the address under it, until the card is clicked or tapped. The
/// setup drawer's "show QR code" button brings it back (`ControlUi::card`). Only a click
/// on the card itself is taken from the game; keys, pads and wheels go on driving, and on
/// the touch layer a touch that starts on the card reaches no touch control
/// (`ControlUi::card_rect`, read by `touch_view::track_touches`).
pub fn card_ui(
    mut contexts: EguiContexts,
    mut cui: ResMut<crate::control::ControlUi>,
    flags: Res<crate::UiFlags>,
) -> Result {
    if !card_drawn(&mut cui, flags.frozen) {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?.clone();
    let Some(code) = cui.code.as_ref() else {
        return Ok(());
    };
    let shown = show_card(&ctx, code, &cui.urls, cui.lan);
    let r = shown.rect;
    // (`track_touches` runs before this pass, so it reads last frame's place. That is fine:
    // the card does not move, and only a touch in the very frame it first appears reaches
    // what is under it, as it would a moment before the card showed.)
    // (egui points are the window's logical pixels here: this app leaves egui's own
    // scale at 1.)
    cui.card_rect = Some(bevy::math::Rect::new(r.min.x, r.min.y, r.max.x, r.max.y));
    if shown.hide {
        cui.card = false;
        cui.card_rect = None;
    }
    Ok(())
}

/// What one pass of the card left.
pub struct CardShown {
    /// Where the card is.
    pub rect: egui::Rect,
    /// It was clicked or tapped somewhere other than an address or a copy button.
    pub hide: bool,
    /// The places that keep the card when clicked: the addresses and their copy buttons.
    /// (Read by the tests, which click everywhere else on the card.)
    #[cfg_attr(not(test), allow(dead_code))]
    pub keep: Vec<egui::Rect>,
}

/// Draws the card for one pass on `ctx`.
pub fn show_card(ctx: &egui::Context, code: &Qr, urls: &[String], lan: bool) -> CardShown {
    let mut keep = Vec::new();
    let at = [crate::hud::MARGIN, CARD_TOP];
    let (rect, hide) = card_frame(ctx, "tuning_qr", egui::Align2::LEFT_TOP, at, |ui| {
        card(ui, code, urls, lan, &mut keep)
    });
    CardShown { rect, hide, keep }
}

/// The cards' top under the HUD's first rows [px], and the frame's padding.
pub const CARD_TOP: f32 = 84.0;
pub const CARD_PAD: i8 = 14;

/// The card's frame, shared with the "Try this" card (`try_card`): a dark rounded panel
/// anchored on the screen, above the help card, that a click closes (`click_area`).
/// Returns where the card is and whether it was clicked.
pub fn card_frame(
    ctx: &egui::Context,
    id: &str,
    anchor: egui::Align2,
    offset: [f32; 2],
    contents: impl FnOnce(&mut egui::Ui),
) -> (egui::Rect, bool) {
    let (layer, rect, clicked) = click_area(ctx, id, anchor, offset, |ui| {
        egui::Frame::new()
            // (The panel colour without its slight see-through: the help
            // card, which a normal start shows under it, would show through.)
            .fill(egui::Color32::from_rgb(12, 14, 23))
            .stroke(egui::Stroke::new(1.0, crate::help::EDGE))
            .corner_radius(12.0)
            .inner_margin(egui::Margin::same(CARD_PAD))
            .show(ui, contents);
    });
    // Above the help card, which a normal start shows too and which it overlaps.
    ctx.move_to_top(layer);
    (rect, clicked)
}

/// How the panels over the game take the click that closes them (the cards here, the
/// "Try this" card, the help card): an area anchored on the screen whose click is sensed
/// under its contents (`UiBuilder::sense`), so what inside takes its own clicks (the
/// addresses' selection, the copy buttons) keeps them. Every other text on such a panel
/// is not selectable, so a click there is the panel's. The click does not reach the game:
/// the pointer is over an egui area, which the drawer's pass reports each frame
/// (`UiCapture::pointer`), and the camera, the dash's knobs and the clock leave such a
/// pointer alone. Returns the
/// area's layer, where it is and whether it was clicked.
pub fn click_area(
    ctx: &egui::Context,
    id: &str,
    anchor: egui::Align2,
    offset: [f32; 2],
    contents: impl FnOnce(&mut egui::Ui),
) -> (egui::LayerId, egui::Rect, bool) {
    let shown = egui::Area::new(egui::Id::new(id))
        .order(egui::Order::Foreground)
        .anchor(anchor, offset)
        .show(ctx, |ui| {
            ui.scope_builder(egui::UiBuilder::new().sense(egui::Sense::click()), contents)
                .response
        });
    (shown.response.layer_id, shown.response.rect, shown.inner.clicked())
}

/// A line of text that does not take clicks or selection (on the card: a click on it is
/// the card's).
pub fn plain(ui: &mut egui::Ui, text: egui::RichText) {
    ui.add(egui::Label::new(text).selectable(false).wrap());
}

pub const DIM_TEXT: egui::Color32 = egui::Color32::from_rgb(150, 156, 178);

/// The card's contents.
fn card(ui: &mut egui::Ui, code: &Qr, urls: &[String], lan: bool, keep: &mut Vec<egui::Rect>) {
    let Some(url) = urls.last() else {
        return;
    };
    let width = CODE_PX + 80.0;
    ui.set_width(width);
    ui.spacing_mut().item_spacing.y = 6.0;
    plain(
        ui,
        egui::RichText::new("TUNING PAGE")
            .size(13.0)
            .color(egui::Color32::from_rgb(255, 140, 13))
            .strong(),
    );
    // The code: whole pixels a module, on white, quiet zone included.
    let n = code.width + 2 * QUIET;
    let px = (CODE_PX / n as f32).floor().max(2.0);
    let side = px * n as f32;
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, 4.0, egui::Color32::WHITE);
        let q = QUIET as i64;
        for y in 0..code.width as i64 {
            for x in 0..code.width as i64 {
                if code.dark(x, y) {
                    let min = rect.min + egui::vec2((x + q) as f32 * px, (y + q) as f32 * px);
                    p.rect_filled(
                        egui::Rect::from_min_size(min, egui::vec2(px, px)),
                        0.0,
                        egui::Color32::BLACK,
                    );
                }
            }
        }
    });
    keep.extend(address_rows(ui, urls, true));
    plain(
        ui,
        egui::RichText::new(format!(
            "{} Click elsewhere on the card to hide it: the addresses stay in the setup drawer ({}).",
            advice(url, lan, true),
            crate::controls::keymap::fixed_label(crate::controls::Function::Drawer)
        ))
        .size(12.0)
        .color(DIM_TEXT),
    );
}

/// The copy button's hover text, naming the copy key of the platform the game runs on.
pub fn copy_hint(p: crate::controls::keymap::Platform) -> String {
    format!("Copy the address (or select it and press {})", p.copy_key())
}

/// The addresses with their labels (`labelled`; `code_shown`: a QR code is shown with
/// them), each selectable (the copy key copies the selection: Cmd+C on macOS, Ctrl+C on
/// Windows and Linux) and with a "copy" button
/// that copies it whole (`egui_copy` takes it to the clipboard and says whether that
/// worked). Returns the places of the addresses and the buttons. (The card and the setup
/// drawer.)
pub fn address_rows(ui: &mut egui::Ui, urls: &[String], code_shown: bool) -> Vec<egui::Rect> {
    let mut keep = Vec::new();
    for (label, u) in labelled(urls, code_shown) {
        ui.horizontal(|ui| {
            ui.add(
                egui::Label::new(egui::RichText::new(label).size(12.0).color(DIM_TEXT))
                    .selectable(false),
            );
            let b = ui
                .small_button("copy")
                .on_hover_text(copy_hint(crate::controls::keymap::Platform::here()));
            if b.clicked() {
                ui.ctx().copy_text(u.to_string());
            }
            keep.push(b.rect);
        });
        let a = ui.add(
            egui::Label::new(
                egui::RichText::new(u)
                    .size(13.0)
                    .monospace()
                    .color(egui::Color32::from_rgb(242, 242, 247)),
            )
            .selectable(true)
            .wrap(),
        );
        keep.push(a.rect);
    }
    keep
}

#[cfg(test)]
mod tests {
    #[test]
    fn copy_hint_names_this_platforms_key() {
        use crate::controls::keymap::Platform::*;
        assert!(super::copy_hint(Apple).ends_with("press Cmd+C)"));
        assert!(super::copy_hint(Windows).ends_with("press Ctrl+C)"));
        assert!(super::copy_hint(Linux).ends_with("press Ctrl+C)"));
    }

    use super::*;

    // A reader of our own, from the standard (ISO/IEC 18004): enough for codes at level M,
    // versions 1 to 6 (addresses up to 106 bytes; the longest tuning page address is 98),
    // in byte, digits and capitals modes. Read here: versions 3 and 6, ours and another
    // encoder's.

    /// Data codewords of each block, and error-correction codewords per block, at level M.
    fn blocks_m(version: usize) -> (Vec<usize>, usize) {
        match version {
            1 => (vec![16], 10),
            2 => (vec![28], 16),
            3 => (vec![44], 26),
            4 => (vec![32; 2], 18),
            5 => (vec![43; 2], 24),
            6 => (vec![27; 4], 16),
            _ => panic!("version {version} is beyond this reader"),
        }
    }

    fn alignment(version: usize) -> Vec<usize> {
        match version {
            1 => vec![],
            2..=6 => vec![6, 10 + 4 * version],
            _ => unreachable!(),
        }
    }

    /// The 15 format bits for level bits `ec` and `mask`: BCH(15,5), XOR 0x5412.
    fn format_bits(ec: u32, mask: u32) -> u32 {
        let d = (ec << 3) | mask;
        let mut rem = d << 10;
        for i in (10..15).rev() {
            if rem >> i & 1 == 1 {
                rem ^= 0x537 << (i - 10);
            }
        }
        ((d << 10) | rem) ^ 0x5412
    }

    /// GF(256) over x^8 + x^4 + x^3 + x^2 + 1, as QR codes use.
    struct Gf {
        exp: [u8; 512],
        log: [u8; 256],
    }
    impl Gf {
        fn new() -> Gf {
            let mut g = Gf {
                exp: [0; 512],
                log: [0; 256],
            };
            let mut x: u16 = 1;
            for i in 0..255 {
                g.exp[i] = x as u8;
                g.exp[i + 255] = x as u8;
                g.log[x as usize] = i as u8;
                x <<= 1;
                if x & 0x100 != 0 {
                    x ^= 0x11d;
                }
            }
            g
        }
        fn mul(&self, a: u8, b: u8) -> u8 {
            if a == 0 || b == 0 {
                0
            } else {
                self.exp[self.log[a as usize] as usize + self.log[b as usize] as usize]
            }
        }
        /// The error-correction codewords of `data`: the remainder of data * x^n divided
        /// by the generator (x - a^0)(x - a^1)...(x - a^(n-1)).
        fn ec(&self, data: &[u8], n: usize) -> Vec<u8> {
            let mut g = vec![1u8];
            for i in 0..n {
                let mut next = vec![0u8; g.len() + 1];
                for (j, &c) in g.iter().enumerate() {
                    next[j] ^= c;
                    next[j + 1] ^= self.mul(c, self.exp[i]);
                }
                g = next;
            }
            let mut rem = vec![0u8; n];
            for &d in data {
                let f = d ^ rem[0];
                rem.rotate_left(1);
                rem[n - 1] = 0;
                for k in 0..n {
                    rem[k] ^= self.mul(g[k + 1], f);
                }
            }
            rem
        }
    }

    /// Read a level-M byte-mode code of `width` modules (`dark(x, y)`), checking its
    /// format bits and every block's error-correction codewords on the way.
    fn read(width: usize, dark: &dyn Fn(usize, usize) -> bool) -> Result<String, String> {
        let n = width;
        if n < 21 || (n - 17) % 4 != 0 {
            return Err(format!("{n} modules is no QR code size"));
        }
        let version = (n - 17) / 4;
        if version > 6 {
            return Err(format!("version {version} is beyond this reader"));
        }
        // Format bits, the copy around the top-left finder.
        let mut f = 0u32;
        let spots = (0..6)
            .map(|x| (x, 8))
            .chain([(7, 8), (8, 8), (8, 7)])
            .chain((0..6).rev().map(|y| (8, y)));
        for (x, y) in spots {
            f = (f << 1) | dark(x, y) as u32;
        }
        let (ec, mask) = (0..4u32)
            .flat_map(|e| (0..8u32).map(move |m| (e, m)))
            .find(|&(e, m)| format_bits(e, m) == f)
            .ok_or(format!("format bits {f:015b} are not a valid word"))?;
        if ec != 0b00 {
            return Err(format!("level bits {ec:02b}, not M"));
        }
        // The second copy (bottom left and top right) must agree.
        let mut f2 = 0u32;
        let spots2 = (0..7)
            .map(|i| (8, n - 1 - i))
            .chain((0..8).map(|i| (n - 8 + i, 8)));
        for (x, y) in spots2 {
            f2 = (f2 << 1) | dark(x, y) as u32;
        }
        if f2 != f {
            return Err(format!("format copies differ: {f:015b} {f2:015b}"));
        }
        if !dark(8, n - 8) {
            return Err("the dark module is light".into());
        }
        // The fixed patterns: three finders (7 x 7 rings round a 3 x 3 centre) in their
        // light separators, the timing rows between them, the alignment patterns (5 x 5
        // rings round one module).
        let al = alignment(version);
        for (fx, fy) in [(0, 0), (n - 7, 0), (0, n - 7)] {
            for dy in -1i64..8 {
                for dx in -1i64..8 {
                    let (x, y) = (fx as i64 + dx, fy as i64 + dy);
                    if x < 0 || y < 0 || x >= n as i64 || y >= n as i64 {
                        continue;
                    }
                    let ring = dx.min(dy).min(6 - dx).min(6 - dy);
                    let want = ring == 0 || ring >= 2; // (-1: the separator)
                    if dark(x as usize, y as usize) != want {
                        return Err(format!("finder at {fx},{fy}: module {x},{y} is wrong"));
                    }
                }
            }
        }
        for i in 8..n - 8 {
            if dark(i, 6) != (i % 2 == 0) || dark(6, i) != (i % 2 == 0) {
                return Err(format!("timing pattern wrong at {i}"));
            }
        }
        let last = al.last().copied();
        for &cy in &al {
            for &cx in &al {
                if (cx == 6 && cy == 6)
                    || (cx == 6 && Some(cy) == last)
                    || (cy == 6 && Some(cx) == last)
                {
                    continue;
                }
                for y in cy - 2..=cy + 2 {
                    for x in cx - 2..=cx + 2 {
                        let ring = x.abs_diff(cx).max(y.abs_diff(cy));
                        if dark(x, y) != (ring != 1) {
                            return Err(format!("alignment pattern at {cx},{cy} is wrong"));
                        }
                    }
                }
            }
        }
        // Which modules are not data: finders with separators and format bits, timing,
        // alignment patterns.
        let function = |x: usize, y: usize| {
            let finder = (x < 9 && y < 9) || (x >= n - 8 && y < 9) || (x < 9 && y >= n - 8);
            let align = al.iter().any(|&cy| {
                al.iter().any(|&cx| {
                    let on_finder = (cx == 6 && cy == 6)
                        || (cx == 6 && cy == *al.last().unwrap())
                        || (cy == 6 && cx == *al.last().unwrap());
                    !on_finder && x.abs_diff(cx) <= 2 && y.abs_diff(cy) <= 2
                })
            });
            finder || align || x == 6 || y == 6
        };
        let masked = |x: usize, y: usize| {
            let (i, j) = (y, x);
            match mask {
                0 => (i + j) % 2 == 0,
                1 => i % 2 == 0,
                2 => j % 3 == 0,
                3 => (i + j) % 3 == 0,
                4 => (i / 2 + j / 3) % 2 == 0,
                5 => (i * j) % 2 + (i * j) % 3 == 0,
                6 => ((i * j) % 2 + (i * j) % 3) % 2 == 0,
                _ => ((i + j) % 2 + (i * j) % 3) % 2 == 0,
            }
        };
        // The modules in their order: column pairs from the right, up and down in turn,
        // the timing column skipped.
        let mut bits = Vec::new();
        let mut right = n as i64 - 1;
        let mut upward = true;
        while right > 0 {
            if right == 6 {
                right = 5;
            }
            for k in 0..n {
                let y = if upward { n - 1 - k } else { k };
                for x in [right as usize, right as usize - 1] {
                    if !function(x, y) {
                        bits.push(dark(x, y) ^ masked(x, y));
                    }
                }
            }
            upward = !upward;
            right -= 2;
        }
        let codewords: Vec<u8> = bits
            .chunks(8)
            .filter(|c| c.len() == 8)
            .map(|c| c.iter().fold(0u8, |b, &bit| (b << 1) | bit as u8))
            .collect();
        // Undo the interleaving and check each block.
        let (sizes, ecn) = blocks_m(version);
        let total: usize = sizes.iter().sum::<usize>() + ecn * sizes.len();
        if codewords.len() != total {
            return Err(format!(
                "{} codewords read, {total} expected",
                codewords.len()
            ));
        }
        let mut blocks: Vec<Vec<u8>> = vec![Vec::new(); sizes.len()];
        let mut it = codewords.iter();
        for i in 0..*sizes.iter().max().unwrap() {
            for (b, &s) in sizes.iter().enumerate() {
                if i < s {
                    blocks[b].push(*it.next().unwrap());
                }
            }
        }
        let mut ecs: Vec<Vec<u8>> = vec![Vec::new(); sizes.len()];
        for _ in 0..ecn {
            for e in ecs.iter_mut() {
                e.push(*it.next().unwrap());
            }
        }
        let gf = Gf::new();
        for (b, (data, e)) in blocks.iter().zip(&ecs).enumerate() {
            if gf.ec(data, ecn) != *e {
                return Err(format!(
                    "block {b}: error-correction codewords do not match"
                ));
            }
        }
        // Segments, each a mode, a count and its data, to a 0000 terminator or the end:
        // byte mode (0100), and the digits (0001) and capitals (0010) modes another encoder
        // may mix in.
        let data: Vec<bool> = blocks
            .concat()
            .iter()
            .flat_map(|&c| (0..8).rev().map(move |i| c >> i & 1 == 1))
            .collect();
        let num = |from: usize, len: usize| -> Result<usize, String> {
            let bits = data.get(from..from + len).ok_or("data runs past the end")?;
            Ok(bits.iter().fold(0usize, |v, &b| (v << 1) | b as usize))
        };
        const CAPITALS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";
        let big = version > 9;
        let mut bytes = Vec::new();
        let mut at = 0;
        while at + 4 <= data.len() {
            let mode = num(at, 4)?;
            at += 4;
            match mode {
                0 => break,
                0b0100 => {
                    let cb = if big { 16 } else { 8 };
                    let count = num(at, cb)?;
                    at += cb;
                    for _ in 0..count {
                        bytes.push(num(at, 8)? as u8);
                        at += 8;
                    }
                }
                0b0001 => {
                    let cb = if big { 12 } else { 10 };
                    let mut count = num(at, cb)?;
                    at += cb;
                    while count > 0 {
                        let (digits, len) = match count {
                            1 => (1, 4),
                            2 => (2, 7),
                            _ => (3, 10),
                        };
                        bytes.extend(format!("{:0digits$}", num(at, len)?).bytes());
                        at += len;
                        count -= digits;
                    }
                }
                0b0010 => {
                    let cb = if big { 11 } else { 9 };
                    let mut count = num(at, cb)?;
                    at += cb;
                    while count > 0 {
                        if count >= 2 {
                            let v = num(at, 11)?;
                            bytes.extend([CAPITALS[v / 45], CAPITALS[v % 45]]);
                            at += 11;
                            count -= 2;
                        } else {
                            bytes.push(CAPITALS[num(at, 6)?]);
                            at += 6;
                            count -= 1;
                        }
                    }
                }
                m => return Err(format!("mode {m:04b} is beyond this reader")),
            }
        }
        String::from_utf8(bytes).map_err(|e| e.to_string())
    }

    fn read_qr(q: &Qr) -> Result<String, String> {
        read(q.width, &|x, y| q.dark(x as i64, y as i64))
    }

    /// The reader on a matrix made by another encoder (the system's QR code generator,
    /// level M, of the address below; 0 light, 1 dark), so it is not only checked against
    /// the encoder it checks.
    #[test]
    fn reader_reads_another_encoders_code() {
        for (matrix, text, width) in [
            (
                OTHER_ENCODER,
                "http://127.0.0.1:47777/?key=testkey12345".to_string(),
                29,
            ),
            (OTHER_ENCODER_V6, longest_address(), 41),
        ] {
            let rows = matrix
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>();
            let n = rows.len();
            assert_eq!(n, width);
            assert!(rows.iter().all(|r| r.len() == n));
            let got = read(n, &|x, y| rows[y].as_bytes()[x] == b'1').unwrap();
            assert_eq!(got, text);
            // (A finder module changed: refused.)
            let spoilt = read(n, &|x, y| {
                (rows[y].as_bytes()[x] == b'1') ^ (x == 3 && y == 1)
            });
            assert!(spoilt.is_err());
        }
    }

    /// The longest key (64 characters) on the longest network address: 98 bytes.
    fn longest_address() -> String {
        format!(
            "http://192.168.100.200:65535/?key={}",
            "a1-".repeat(21) + "z"
        )
    }

    /// The console: on a terminal the addresses, the code and the advice; elsewhere the
    /// addresses and the advice only, without escape sequences, and no word of scanning
    /// when no code goes with them. An address only this computer opens is not offered to
    /// a phone: with `--control` the advice is `--control-lan`, with `--control-lan` (no
    /// network address found) the network connection.
    #[test]
    fn console_block_for_terminal_or_file() {
        let here = "http://127.0.0.1:47777/?key=testkey12345".to_string();
        let net = "http://192.168.1.20:47777/?key=testkey12345".to_string();
        let both = vec![here.clone(), net.clone()];
        let q = Qr::new(&net).unwrap();
        let tty = console_block(&both, Some(&q), true, true);
        assert!(tty.contains(&here) && tty.contains(&net));
        assert!(tty.contains(&q.terminal()));
        assert!(tty.contains("Scan with a phone"));
        let file = console_block(&both, Some(&q), false, true);
        assert!(file.contains(&here) && file.contains(&net));
        assert!(!file.contains('\x1b') && !file.contains('\u{2580}'));
        assert!(!file.contains("Scan") && file.contains("Type the address"));
        // (No code could be made: no scanning either.)
        let none = console_block(&both, None, true, true);
        assert!(!none.contains("Scan") && none.contains("Type the address"));
        let one = std::slice::from_ref(&here);
        let local = console_block(one, Qr::new(&here).as_ref(), true, false);
        assert!(!local.contains("Scan") && local.contains("This computer only"));
        assert!(local.contains("--control-lan"));
        let lost = console_block(one, Qr::new(&here).as_ref(), true, true);
        assert!(!lost.contains("Scan") && !lost.contains("start the game with --control-lan"));
        assert!(lost.contains("No network address was found") && lost.contains("restart"));
        assert!(this_computer_only(&here) && !this_computer_only(&net));
        // Each address alone on its line (nothing before or after it, no colour codes),
        // on a terminal and to a file.
        for block in [&tty, &file, &local] {
            let lines: Vec<&str> = block.lines().collect();
            for u in [&here, &net] {
                if block.contains(u.as_str()) {
                    assert!(
                        lines.contains(&u.as_str()),
                        "{u} not alone on a line:\n{block}"
                    );
                    assert_eq!(block.matches(u.as_str()).count(), 1);
                }
            }
        }
        assert_eq!(console_block(&[], None, true, false), "");
    }

    /// The labels: with a network address, this computer's first and the network one
    /// marked as the one in the code; with this computer's alone, that one; "in the code"
    /// only when a code is shown with them.
    #[test]
    fn addresses_labelled() {
        let here = "http://127.0.0.1:47777/?key=k".to_string();
        let net = "http://192.168.1.20:47777/?key=k".to_string();
        let both = [here.clone(), net.clone()];
        assert_eq!(
            labelled(&both, true),
            [
                ("On this computer:", here.as_str()),
                ("On the network (in the code):", net.as_str())
            ]
        );
        assert_eq!(
            labelled(&both, false),
            [
                ("On this computer:", here.as_str()),
                ("On the network:", net.as_str())
            ]
        );
        let one = std::slice::from_ref(&here);
        assert_eq!(
            labelled(one, true),
            [("On this computer (in the code):", here.as_str())]
        );
        assert_eq!(labelled(one, false), [("On this computer:", here.as_str())]);
        assert!(labelled(&[], true).is_empty());
        // The console to a file: no code, so no "in the code".
        let q = Qr::new(&net).unwrap();
        assert!(!console_block(&both, Some(&q), false, true).contains("in the code"));
        assert!(
            console_block(&both, Some(&q), true, true).contains("On the network (in the code):")
        );
    }

    /// One click on the card at `at`, driven through egui itself: passes to lay it out,
    /// one with the button pressed there, one with it released. What the last pass left,
    /// and the text copied in it.
    fn click_card(at: Option<egui::Pos2>, urls: &[String]) -> (CardShown, Vec<String>) {
        let ctx = egui::Context::default();
        let code = Qr::new(urls.last().unwrap()).unwrap();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 900.0));
        let pass = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            ctx.begin_pass(input);
            let shown = Some(show_card(&ctx, &code, urls, false));
            let out = ctx.end_pass();
            let copied = out
                .platform_output
                .commands
                .iter()
                .filter_map(|c| match c {
                    egui::OutputCommand::CopyText(t) => Some(t.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>();
            (shown.unwrap(), copied)
        };
        // (Two passes: egui sizes a new area in its first, unseen and not clickable.)
        pass(vec![]);
        let laid = pass(vec![]);
        let Some(at) = at else { return laid };
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        pass(vec![egui::Event::PointerMoved(at), button(true)]);
        pass(vec![button(false)])
    }

    /// A click anywhere on the card hides it (the title, the code, the labels, the advice
    /// text), but not on an address (it selects) nor on a copy button (it copies).
    #[test]
    fn card_click_hides_but_not_on_an_address_or_copy() {
        let urls = vec![
            "http://127.0.0.1:47777/?key=testkey12345".to_string(),
            "http://192.168.1.20:47777/?key=testkey12345".to_string(),
        ];
        let (laid, _) = click_card(None, &urls);
        assert_eq!(laid.keep.len(), 4, "two addresses, two buttons");
        // Across the card, every 15 points, away from what keeps it.
        let r = laid.rect.shrink(3.0);
        let near = |p: egui::Pos2| laid.keep.iter().any(|k| k.expand(3.0).contains(p));
        let mut tried = 0;
        let mut y = r.top();
        while y < r.bottom() {
            let mut x = r.left();
            while x < r.right() {
                let p = egui::pos2(x, y);
                if !near(p) {
                    assert!(
                        click_card(Some(p), &urls).0.hide,
                        "a click at {p:?} kept the card"
                    );
                    tried += 1;
                }
                x += 15.0;
            }
            y += 15.0;
        }
        assert!(tried > 300, "{tried}");
        // The addresses and the buttons keep it; a button copies its address.
        for (i, k) in laid.keep.iter().enumerate() {
            let (shown, copied) = click_card(Some(k.center()), &urls);
            assert!(!shown.hide, "keep {i} hid the card");
            if i % 2 == 0 {
                assert_eq!(copied, [urls[i / 2].clone()], "button {i}");
            } else {
                assert!(copied.is_empty());
            }
        }
    }

    /// The card's place is cleared whenever the card is not drawn (hidden, note mode), so
    /// that touches there reach the touch controls again.
    #[test]
    fn card_place_cleared_when_not_drawn() {
        let url = "http://127.0.0.1:47777/?key=testkey12345".to_string();
        let mut cui = crate::control::ControlUi {
            urls: vec![url.clone()],
            code: Qr::new(&url),
            card: true,
            ..Default::default()
        };
        let place = Some(bevy::math::Rect::new(16.0, 84.0, 386.0, 460.0));
        cui.card_rect = place;
        assert!(card_drawn(&mut cui, false));
        assert_eq!(cui.card_rect, place, "kept while drawn (the pass sets it)");
        assert!(!card_drawn(&mut cui, true), "note mode");
        assert_eq!(cui.card_rect, None);
        cui.card_rect = place;
        cui.card = false;
        assert!(!card_drawn(&mut cui, false), "hidden");
        assert_eq!(cui.card_rect, None);
    }

    /// Tuning page addresses, from the shortest to the longest a key allows, read back.
    #[test]
    fn codes_read_back() {
        for url in [
            "http://127.0.0.1:47777/?key=k7m2xq9fha",
            "http://192.168.1.20:47777/?key=k7m2xq9fha",
            "http://192.168.100.200:65535/?key=testkey12345",
            &longest_address(),
        ] {
            let q = Qr::new(url).unwrap();
            assert_eq!(read_qr(&q).as_deref(), Ok(url), "{url}");
            // (The reader is a check: one data module changed and it refuses the code.)
            let n = q.width;
            let flipped = read(n, &|x, y| {
                q.dark(x as i64, y as i64) ^ (x == n - 1 && y == n - 1)
            });
            assert!(flipped.is_err(), "{url}");
        }
        // (A 10-character key on a network address, 41 bytes: version 3, 29 modules; the
        // longest key on the longest address, 98 bytes: version 6, 41 modules.)
        assert_eq!(
            Qr::new("http://192.168.1.20:47777/?key=k7m2xq9fha")
                .unwrap()
                .width,
            29
        );
        let longest = longest_address();
        assert_eq!(longest.len(), 98);
        assert_eq!(Qr::new(&longest).unwrap().width, 41);
    }

    /// The terminal picture: two module rows a line, the quiet zone all round, both
    /// colours set, and the modules where the code has them.
    #[test]
    fn terminal_picture() {
        let q = Qr::new("http://127.0.0.1:47777/?key=testkey12345").unwrap();
        let t = q.terminal();
        let n = q.width + 2 * QUIET;
        let lines: Vec<&str> = t.lines().collect();
        assert_eq!(lines.len(), n.div_ceil(2));
        // Back to modules: each half block's foreground is the upper module, its
        // background the lower one.
        let mut modules = vec![vec![false; n]; 2 * lines.len()];
        for (r, line) in lines.iter().enumerate() {
            assert!(line.ends_with("\x1b[0m"));
            let (mut fg, mut bg) = (0u8, 0u8);
            let mut col = 0;
            let mut rest = *line;
            while !rest.is_empty() {
                if let Some(s) = rest.strip_prefix("\x1b[38;5;") {
                    let end = s.find('m').unwrap();
                    fg = s[..end].parse().unwrap();
                    rest = &s[end + 1..];
                } else if let Some(s) = rest.strip_prefix("\x1b[48;5;") {
                    let end = s.find('m').unwrap();
                    bg = s[..end].parse().unwrap();
                    rest = &s[end + 1..];
                } else if let Some(s) = rest.strip_prefix('\u{2580}') {
                    assert!([16, 231].contains(&fg) && [16, 231].contains(&bg));
                    modules[2 * r][col] = fg == 16;
                    modules[2 * r + 1][col] = bg == 16;
                    col += 1;
                    rest = s;
                } else {
                    assert_eq!(rest, "\x1b[0m");
                    break;
                }
            }
            assert_eq!(col, n);
        }
        let q4 = QUIET as i64;
        for (y, row) in modules.iter().enumerate() {
            for (x, &d) in row.iter().enumerate() {
                assert_eq!(d, q.dark(x as i64 - q4, y as i64 - q4), "module {x},{y}");
            }
        }
    }

    /// The other encoder's code for "http://127.0.0.1:47777/?key=testkey12345", level M,
    /// without its quiet zone.
    const OTHER_ENCODER: &str = "
        11111110111101100101001111111
        10000010010001110010101000001
        10111010011010000111001011101
        10111010110110010111101011101
        10111010101110101101001011101
        10000010101000010100001000001
        11111110101010101010101111111
        00000000100001000101100000000
        10001011101101011000111111001
        00111000101011100111101011111
        00110011010010010010100110001
        00001101100010110111010000011
        11010011010001100001111101010
        11011001100100000101100111111
        11111010001111111110101000001
        11101000001001010110100100111
        10001110011101000010111100110
        11100001111101101100111000011
        00000010010010011101011011101
        00111100111000100111011001111
        11101110000101111001111111001
        00000000100010001101100010101
        11111110101111110110101011101
        10000010001101011001100011111
        10111010100011011001111110010
        10111010010110101100100011100
        10111010010011001110011110111
        10000010010110001111010000011
        11111110111101111011101011110
    ";

    /// The other encoder's code for `longest_address()`: version 6, four blocks.
    const OTHER_ENCODER_V6: &str = "
        11111110001111101011000110000011001111111
        10000010001110000011101010010001101000001
        10111010100111111000100000001100101011101
        10111010110100111010011110010110001011101
        10111010111100011101000110000011001011101
        10000010101001001011110011110101101000001
        11111110101010101010101010101010101111111
        00000000100010001110110000001010100000000
        10111110010000001110011100010000001111100
        00010001111111101110010100011100011010111
        11010111011111010001001110100000000000010
        01111100010011010011110011101011011111010
        10100110011111001110000001000110010001101
        00001001001010001110110010011111011011111
        10110011110011000001001000111000010001110
        00000100110101001011110011101011110110010
        11010010010111001111000011000110001000101
        11111001101011001111010111000111010011011
        00101010000111000100010101110000000010111
        10111100000001011111111001011011100010010
        11110110010000010000010010100110011000101
        01111101110111001011011110000111011011011
        10100010001110110100000100010100000010100
        11111001001101101101101000011101100100010
        01111010011011010100110011000110111000100
        00111000100000010010111011101001111011011
        01100111111011110100011010111101100010011
        00100000101110011011101010010011100101000
        00110011011000000110100011010110011001100
        11101000010011011010010001000011011011011
        10100110111111001100111110101100001011111
        10011101010110001010001100011010101100100
        10001110011011110110000111010111111110100
        00000000101100100011000110000010100011011
        11111110000110000010001010001101101011000
        10000010110000110000100100111010100010100
        10111010100010001011011010010110111110101
        10111010111111110101000111100010001101010
        10111010100110111000010011001011111111010
        10000010011011111100110100111100101010110
        11111110100001000001011011011010010110100
    ";
}
