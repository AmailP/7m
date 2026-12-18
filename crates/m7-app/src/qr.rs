//! The tuning page's address as a QR code (`control_web`): printed on the console at start
//! and shown on a card in the game until it is clicked, so a phone can open the page by
//! scanning it instead of typing the address and its key.
//!
//! The code comes from the `qrcode` crate (no dependencies of its own with its default
//! features off): byte mode, error correction level M (15 % of the codewords can be
//! lost), the smallest version that holds the address. The tests decode its output with a
//! reader of our own, written from the QR code standard's rules (format bits, masks,
//! module order, block layout, Reed-Solomon check), which also reads a code made by
//! another encoder.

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

// ---------------------------------------------------------------------------------------
// The card on screen

/// The card's code side on screen, quiet zone included [px] (about 6 cm on a laptop
/// screen: scans from arm's length).
const CODE_PX: f32 = 260.0;

/// With the tuning page served: its address as a QR code on a card (top left, under the
/// HUD's first row), with the address under it, until the card is clicked or tapped. The
/// setup drawer's "show QR code" button brings it back (`ControlUi::card`). Only a click
/// on the card itself is taken from the game; keys, pads and wheels go on driving.
pub fn card_ui(
    mut contexts: EguiContexts,
    mut cui: ResMut<crate::control::ControlUi>,
    flags: Res<crate::UiFlags>,
    mut made: Local<Option<(String, Option<Qr>)>>,
) -> Result {
    // (Not in note mode: the owner's note pictures do not carry the key.)
    if !cui.card || flags.frozen {
        return Ok(());
    }
    let Some(url) = cui.urls.last().cloned() else {
        return Ok(());
    };
    if made.as_ref().is_none_or(|(u, _)| *u != url) {
        *made = Some((url.clone(), Qr::new(&url)));
    }
    let Some((_, Some(code))) = made.as_ref() else {
        return Ok(());
    };
    let ctx = contexts.ctx_mut()?.clone();
    let shown = egui::Area::new(egui::Id::new("tuning_qr"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::LEFT_TOP, [16.0, 84.0])
        .show(&ctx, |ui| {
            egui::Frame::new()
                // (The panel colour without its slight see-through: the help card, which a
                // normal start shows under it, would show through.)
                .fill(egui::Color32::from_rgb(12, 14, 23))
                .stroke(egui::Stroke::new(1.0, crate::help::EDGE))
                .corner_radius(12.0)
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| card(ui, code, &url))
                .response
                .interact(egui::Sense::click())
        });
    // Above the help card, which a normal start shows too and which it overlaps.
    ctx.move_to_top(shown.response.layer_id);
    if shown.inner.clicked() {
        cui.card = false;
    }
    Ok(())
}

fn card(ui: &mut egui::Ui, code: &Qr, url: &str) {
    let width = CODE_PX + 80.0;
    ui.set_width(width);
    ui.spacing_mut().item_spacing.y = 6.0;
    ui.label(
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
    ui.add(
        egui::Label::new(
            egui::RichText::new(url)
                .size(13.0)
                .monospace()
                .color(egui::Color32::from_rgb(242, 242, 247)),
        )
        .wrap(),
    );
    ui.label(
        egui::RichText::new(
            "Scan with a phone to open the tuning page. Click to hide: the address stays in the setup drawer (Tab).",
        )
            .size(12.0)
            .color(egui::Color32::from_rgb(150, 156, 178)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    // A reader of our own, from the standard (ISO/IEC 18004): enough for codes at level M,
    // versions 1 to 10 (addresses up to 213 bytes), in byte, digits and capitals modes.

    /// Data codewords of each block, and error-correction codewords per block, at level M.
    fn blocks_m(version: usize) -> (Vec<usize>, usize) {
        match version {
            1 => (vec![16], 10),
            2 => (vec![28], 16),
            3 => (vec![44], 26),
            4 => (vec![32; 2], 18),
            5 => (vec![43; 2], 24),
            6 => (vec![27; 4], 16),
            7 => (vec![31; 4], 18),
            8 => (vec![38, 38, 39, 39], 22),
            9 => (vec![36, 36, 36, 37, 37], 22),
            10 => (vec![43, 43, 43, 43, 44], 26),
            _ => panic!("version {version} is beyond this reader"),
        }
    }

    fn alignment(version: usize) -> Vec<usize> {
        match version {
            1 => vec![],
            2..=6 => vec![6, 10 + 4 * version],
            7 => vec![6, 22, 38],
            8 => vec![6, 24, 42],
            9 => vec![6, 26, 46],
            10 => vec![6, 28, 50],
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
        // Which modules are not data: finders with separators and format bits, timing,
        // alignment patterns, version bits.
        let al = alignment(version);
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
            let version_bits = version >= 7
                && ((x >= n - 11 && x < n - 8 && y < 6) || (y >= n - 11 && y < n - 8 && x < 6));
            finder || align || version_bits || x == 6 || y == 6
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
        let rows = OTHER_ENCODER
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>();
        let n = rows.len();
        assert!(rows.iter().all(|r| r.len() == n));
        let got = read(n, &|x, y| rows[y].as_bytes()[x] == b'1').unwrap();
        assert_eq!(got, "http://127.0.0.1:47777/?key=testkey12345");
    }

    /// Tuning page addresses, from the shortest to the longest a key allows, read back.
    #[test]
    fn codes_read_back() {
        for url in [
            "http://127.0.0.1:47777/?key=k7m2xq9fha",
            "http://192.168.1.20:47777/?key=k7m2xq9fha",
            "http://192.168.100.200:65535/?key=testkey12345",
            &format!(
                "http://192.168.100.200:65535/?key={}",
                "a1-".repeat(21) + "z"
            ),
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
        let longest = format!(
            "http://192.168.100.200:65535/?key={}",
            "a1-".repeat(21) + "z"
        );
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
}
