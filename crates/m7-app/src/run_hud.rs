//! The run HUD, drawn in egui (the Bevy HUD's font has no "—", "·" or "−"): the readout
//! at the top (the total, the counts, what to do next, the car's best and the place's
//! record), the penalty pop-ups under it, the loop's lap card and the visit's summary
//! under those, the lap list at the right edge, and the yard's finish card, higher in
//! the middle, once the car has stopped at the finish. Nothing is in the middle of the
//! picture while driving.
//!
//! What it shows comes from `course_run` (`readout`, the `HudEvent` queue) and `results`
//! (the cards' lines); this module only keeps what is on screen (`RunHud`) and lays it
//! out. It draws on a background layer and takes no input. Ages run on the HUD's own
//! clock (`RunHud::tick`): real seconds while the game runs, held through any pause, so
//! a card paused over is still there on resume.

use crate::course_run::{HudEvent, Readout, Runs};
use crate::results::{self, CardLine, Style};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use egui::{pos2, vec2, Color32, Pos2, Rect, Vec2};
use std::sync::Arc;

pub struct RunHudPlugin;

impl Plugin for RunHudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RunHud>().add_systems(
            EguiPrimaryContextPass,
            run_hud_ui.after(crate::drawer::drawer_ui),
        );
    }
}

/// A pop-up's life [s] (the spec: about 1.5 s).
pub const POPUP_S: f64 = 1.5;
/// A pop-up is at full strength until this age [s], then fades to nothing at `POPUP_S`.
/// Design choice, assumed: long enough to read three words at a glance (about 0.3 s a
/// word), the rest of its life the fade.
pub const POPUP_FULL_S: f64 = 0.9;
/// How far a pop-up floats up over its life [pt]. Design choice, assumed: about one
/// line of its own text, enough to read as rising without reaching the readout.
pub const POPUP_RISE: f32 = 24.0;
/// The most pop-ups at once; one more pushes the oldest out. Design choice, assumed:
/// three, one of each kind of penalty in the same moment.
pub const POPUPS_MAX: usize = 3;
/// The pop-ups under one that has gone close up over this time [s]. Design choice,
/// assumed: quick enough to be done before the next one fades, slow enough not to jump.
pub const POPUP_CLOSE_S: f64 = 0.2;
/// The lap card's time on screen [s] (the spec: about 4 s).
pub const LAP_CARD_S: f64 = 4.0;
/// The summary's time on screen [s]. Design choice, assumed: six short lines at about
/// 1.5 s a line; a start or a restart closes it sooner.
pub const SUMMARY_S: f64 = 10.0;
/// The yard's finish card at most [s]. Design choice, assumed: twice the summary's
/// time, for a card the driver stops to read; driving off closes it sooner.
pub const CARD_MAX_S: f64 = 20.0;
/// The finish card goes once it is shown whole and the car is faster than this [m/s].
/// Design choice, assumed: walking pace (5.4 km/h), above the creep of a car held on
/// the brake after the finish, well below any driving off.
pub const CARD_OFF_SPEED: f64 = 1.5;
/// A card fades out over its last moments [s]. Design choice, assumed: as short as a
/// pop-up's own fade is long.
const CARD_FADE_S: f64 = 0.5;

/// A pop-up `age` seconds old: how far it has risen [pt] and how strong it is (0 to 1);
/// `None` once gone. It rises fast, then slows (the square's ease-out).
pub fn popup_look(age: f64) -> Option<(f32, f32)> {
    if !(0.0..=POPUP_S).contains(&age) {
        return None;
    }
    let x = age / POPUP_S;
    let rise = POPUP_RISE as f64 * (1.0 - (1.0 - x) * (1.0 - x));
    let alpha = 1.0 - ((age - POPUP_FULL_S) / (POPUP_S - POPUP_FULL_S)).clamp(0.0, 1.0);
    Some((rise as f32, alpha as f32))
}

/// Whether the yard's finish card goes: shown whole and the car driven off, or too old.
pub fn card_closes(age: f64, speed: f64, revealed: bool) -> bool {
    (revealed && speed > CARD_OFF_SPEED) || age > CARD_MAX_S
}

/// How strong a card that lives `life` seconds is at `age` (1, then fading to 0 over
/// its last `CARD_FADE_S`).
fn card_alpha(age: f64, life: f64) -> f32 {
    ((life - age) / CARD_FADE_S).clamp(0.0, 1.0) as f32
}

#[derive(Clone, Debug, PartialEq)]
struct Popup {
    text: String,
    born: f64,
}

/// How much of a row a pop-up `age` seconds old takes: all of it while it shows, then
/// closing up over `POPUP_CLOSE_S`.
fn popup_room(age: f64) -> f32 {
    (1.0 - (age - POPUP_S) / POPUP_CLOSE_S).clamp(0.0, 1.0) as f32
}

#[derive(Clone, Debug, PartialEq)]
struct Card {
    lines: Vec<CardLine>,
    born: f64,
    /// A try's: it stays until the car, once it stood, drives off (`stood`), and says all that is to be said.
    a_try: bool,
    stood: bool,
}

/// What of the run is on screen now.
#[derive(Resource, Default)]
pub struct RunHud {
    popups: Vec<Popup>,
    finish: Option<Card>,
    lap: Option<Card>,
    summary: Option<Card>,
    /// The HUD's clock [s]: real seconds while the game runs, standing still through any
    /// pause (`tick`). Pop-ups and cards are born and aged on it.
    clock: f64,
    /// The game is held this frame (`tick`): nothing expires (`expire`).
    held: bool,
    /// For pictures (`results_demo`): every pop-up this old and every card that old
    /// [s], whatever the clock says, and nothing expires.
    pub pinned: Option<(f64, f64)>,
}

impl RunHud {
    /// A frame of `dt` real seconds: the HUD's clock runs on, unless the game is `held`
    /// (an ordinary pause, a replay, note mode, the name prompt), so that a card paused
    /// over is there on resume with the time it had left.
    pub fn tick(&mut self, dt: f64, held: bool) {
        self.held = held;
        if !held {
            self.clock += dt;
        }
    }

    /// The HUD's clock [s] (`tick`).
    pub fn now(&self) -> f64 {
        self.clock
    }

    /// The readout as shown: without its two best lines while a card that carries them
    /// is showing (the yard's finish card, the visit's summary), so they are on screen
    /// once.
    pub fn readout_shown(&self, mut r: Readout) -> Readout {
        if self.finish.is_some() || self.summary.is_some() {
            r.car_best = None;
            r.record = None;
        }
        r
    }

    /// Takes the run's events at the HUD's time `now`.
    pub fn take(&mut self, events: impl IntoIterator<Item = HudEvent>, now: f64) {
        for e in events {
            let card = |lines| Some(Card { lines, born: now, a_try: false, stood: false });
            match e {
                HudEvent::Penalty(p) => {
                    // One more than `POPUPS_MAX` showing: the oldest goes now.
                    let showing = |p: &&mut Popup| now - p.born <= POPUP_S;
                    let n = self.popups.iter_mut().filter(showing).count();
                    if n >= POPUPS_MAX {
                        if let Some(old) = self.popups.iter_mut().find(showing) {
                            old.born = now - POPUP_S - 1e-9;
                        }
                    }
                    // (the newest at the bottom)
                    self.popups.push(Popup {
                        text: results::popup_text(p),
                        born: now,
                    });
                }
                HudEvent::Finish(lines) => self.finish = card(lines),
                HudEvent::Try(lines) => self.finish = card(lines).map(|c| Card { a_try: true, ..c }),
                HudEvent::Lap(lines) => self.lap = card(lines),
                HudEvent::Summary(lines) => self.summary = card(lines),
                HudEvent::Clear => {
                    self.finish = None;
                    self.lap = None;
                    self.summary = None;
                }
            }
        }
    }

    /// Drops what has had its time at the HUD's time `now`, the car at `speed` [m/s];
    /// nothing while the game is held (`tick`: a replay moves the car, so its speed says
    /// nothing of the driver driving off).
    pub fn expire(&mut self, now: f64, speed: f64) {
        if self.pinned.is_some() || self.held {
            return;
        }
        self.popups.retain(|p| popup_room(now - p.born) > 0.0);
        if self.lap.as_ref().is_some_and(|c| now - c.born > LAP_CARD_S) {
            self.lap = None;
        }
        if self
            .summary
            .as_ref()
            .is_some_and(|c| now - c.born > SUMMARY_S)
        {
            self.summary = None;
        }
        if self.finish.as_mut().is_some_and(|c| {
            let age = now - c.born;
            let revealed = age >= results::reveal_s(c.lines.len());
            if !c.a_try {
                return card_closes(age, speed, revealed);
            }
            // (A race's finish is crossed at speed: a try's card is there until the car has stood and drives
            // off, or for as long as another where it does not stop.)
            c.stood |= revealed && speed <= CARD_OFF_SPEED;
            if c.stood { speed > CARD_OFF_SPEED } else { age > CARD_MAX_S }
        }) {
            self.finish = None;
        }
    }

    /// A frame, after `tick`: takes what the run queued, drops what has had its time (the car
    /// at `speed` [m/s]; the finish card also makes room for the name prompt, `prompt`) and
    /// notes whether a finish or lap card is up (`Runs::card_up`).
    pub fn frame(&mut self, runs: &mut Runs, speed: f64, prompt: bool) {
        let now = self.now();
        self.take(std::mem::take(&mut runs.hud), now);
        self.expire(now, speed);
        if prompt {
            self.close_finish();
        }
        runs.card_up = self.run_card();
    }

    /// The name prompt opened (a start): the finish card makes room for it.
    pub fn close_finish(&mut self) {
        self.finish = None;
    }

    /// Whether a run's finish card or lap card is on screen (`Runs::card_up`).
    pub fn run_card(&self) -> bool {
        self.finish.is_some() || self.lap.is_some()
    }

    /// Whether it is a try's: in the readout's place, whose words are the card's.
    fn try_card(&self) -> bool {
        self.finish.as_ref().is_some_and(|c| c.a_try)
    }

    /// Whether anything of it is on screen.
    fn showing(&self) -> bool {
        !self.popups.is_empty()
            || self.finish.is_some()
            || self.lap.is_some()
            || self.summary.is_some()
    }

    fn popup_age(&self, p: &Popup, now: f64) -> f64 {
        self.pinned.map_or(now - p.born, |a| a.0)
    }

    /// The pop-ups showing at `now`, oldest first: text, rise [pt], strength, and row
    /// under the readout (the rows taken by the older ones, closing up as those go).
    fn popup_rows(&self, now: f64) -> Vec<(&str, f32, f32, f32)> {
        let mut row = 0.0;
        let mut out = Vec::new();
        for p in &self.popups {
            let age = self.popup_age(p, now);
            if let Some((rise, alpha)) = popup_look(age) {
                out.push((p.text.as_str(), rise, alpha, row));
            }
            row += popup_room(age);
        }
        out
    }

    fn card_age(&self, c: &Card, now: f64) -> f64 {
        self.pinned.map_or(now - c.born, |a| a.1)
    }

    /// How strong a card of `life` seconds is at `age` (a pinned one: in full).
    fn card_alpha(&self, age: f64, life: f64) -> f32 {
        if self.pinned.is_some() {
            1.0
        } else {
            card_alpha(age, life)
        }
    }
}

// The HUD's colours: its panel (`hud.rs` `PANEL`: 0.05, 0.06, 0.10 at 0.72), its text,
// and the run's own three.
// (egui blends less densely than Bevy's UI does at the same figure; set by eye beside
// the dials' panel.)
pub(crate) const PANEL: Color32 = Color32::from_rgba_premultiplied(10, 12, 20, 205);
/// The cards' panel: the same colour, solid, for small text over a bright road or the
/// gate's chequers (which are bright enough to show through a panel only just open).
const CARD: Color32 = Color32::from_rgb(13, 15, 25);
pub(crate) const TEXT: Color32 = Color32::from_rgb(242, 242, 247);
const DIM: Color32 = Color32::from_rgb(178, 182, 198);
pub(crate) const GOLD: Color32 = Color32::from_rgb(0xFF, 0xD7, 0x50);
const ORANGE: Color32 = Color32::from_rgb(0xFF, 0xA0, 0x3C);
const GREEN: Color32 = Color32::from_rgb(0x5A, 0xDC, 0x6E);
/// The badge's letters, on its gold.
pub(crate) const ON_GOLD: Color32 = Color32::from_rgb(40, 30, 0);
/// The star beside the visit's best lap.
const STAR: &str = "★";

// Text sizes [pt]. Design choices, assumed: the HUD's own 16 pt for what is read while
// driving, the clock half as big again so the total is the first thing seen, 13 pt (the
// drawer's body) for the lines read standing still.
const BODY: f32 = 16.0;
const CLOCK: f32 = 26.0;
pub(crate) const SMALL: f32 = 13.0;
/// A card's total and a lap card's time [pt]: between the two.
const BIG: f32 = 22.0;
/// The gap between the top column's parts [pt].
const GAP: f32 = 6.0;
/// A pop-up's row [pt]: its text and a little air.
const POPUP_ROW: f32 = 28.0;
/// The lap list's distance from the right edge [pt]: clear of the setup drawer's handle
/// there (15 pt wide), with air between them. Design choice, assumed.
const LIST_INSET: f32 = 28.0;
/// The finish card's top, as a part of the screen's height: higher in the middle,
/// clear of the car in the chase view. Design choice, assumed.
const FINISH_TOP: f32 = 0.22;
/// The font's descent as a part of its size, for setting two sizes on one baseline.
/// An estimate from Fira Mono's metrics (265 units below the baseline in 1000).
const DESCENT: f32 = 0.265;

/// One thing to paint, placed from its block's top left corner.
enum Item {
    Text(Vec2, Arc<egui::Galley>),
    Fill(Rect, f32, Color32),
    /// A rounded outline.
    Ring(Rect, f32, Color32),
    Line(Vec2, Vec2, Color32),
}

/// A laid-out part of the HUD: its size and what it paints.
struct Block {
    size: Vec2,
    items: Vec<Item>,
}

impl Block {
    fn paint(&self, p: &egui::Painter, at: Pos2) {
        for i in &self.items {
            match i {
                Item::Text(o, g) => p.galley(at + *o, g.clone(), TEXT),
                Item::Fill(r, round, c) => {
                    p.rect_filled(r.translate(at.to_vec2()), *round, *c);
                }
                Item::Ring(r, round, c) => {
                    p.rect_stroke(
                        r.translate(at.to_vec2()),
                        *round,
                        egui::Stroke::new(1.5, *c),
                        egui::StrokeKind::Inside,
                    );
                }
                Item::Line(a, b, c) => {
                    p.line_segment([at + *a, at + *b], egui::Stroke::new(1.0, *c));
                }
            }
        }
    }

    /// The block inside a rounded panel, `pad` round it.
    fn framed(mut self, pad: Vec2, fill: Color32) -> Block {
        for i in &mut self.items {
            match i {
                Item::Text(o, _) => *o += pad,
                Item::Fill(r, ..) | Item::Ring(r, ..) => *r = r.translate(pad),
                Item::Line(a, b, _) => {
                    *a += pad;
                    *b += pad;
                }
            }
        }
        let size = self.size + 2.0 * pad;
        let panel = Rect::from_min_size(Pos2::ZERO, size);
        self.items.insert(0, Item::Fill(panel, 8.0, fill));
        Block {
            size,
            items: self.items,
        }
    }
}

/// Text laid out in the HUD's font (the proportional family: the HUD's Fira Mono first,
/// egui's own fonts after it for the dash, the dot, the minus and the star).
pub(crate) fn lay(ctx: &egui::Context, text: &str, size: f32, colour: Color32) -> Arc<egui::Galley> {
    ctx.fonts_mut(|f| f.layout_no_wrap(text.to_string(), egui::FontId::proportional(size), colour))
}

/// Where a row sits across its block.
#[derive(Clone, Copy)]
enum Across {
    Centre,
    /// At the left of a column this wide, the column centred.
    Column(f32),
}

/// Rows of text stacked into a block.
#[derive(Default)]
struct Rows {
    /// Each row: its pieces (placed from the row's left), its width, how it sits.
    rows: Vec<(Vec<(Vec2, Arc<egui::Galley>)>, f32, Across)>,
    w: f32,
    y: f32,
}

impl Rows {
    /// A row of pieces (each with its text size) `gap` apart, on one baseline: the
    /// pieces' bottoms, the smaller lifted by the difference of the descents, so a big
    /// clock and small words stand level.
    fn row(&mut self, pieces: Vec<(Arc<egui::Galley>, f32)>, gap: f32, across: Across) {
        let h = pieces.iter().map(|p| p.0.size().y).fold(0.0, f32::max);
        let big = pieces.iter().map(|p| p.1).fold(0.0, f32::max);
        let mut x = 0.0;
        let mut placed = Vec::new();
        for (g, size) in pieces {
            let lift = (big - size) * DESCENT;
            let w = g.size().x;
            placed.push((vec2(x, self.y + h - g.size().y - lift), g));
            x += w + gap;
        }
        let w = (x - gap).max(0.0);
        self.w = self.w.max(match across {
            Across::Centre => w,
            Across::Column(c) => c.max(w),
        });
        self.rows.push((placed, w, across));
        self.y += h;
    }

    fn space(&mut self, h: f32) {
        self.y += h;
    }

    fn finish(self) -> Block {
        let mut items = Vec::new();
        for (pieces, w, across) in self.rows {
            let x0 = match across {
                Across::Centre => (self.w - w) / 2.0,
                Across::Column(c) => (self.w - c) / 2.0,
            };
            items.extend(
                pieces
                    .into_iter()
                    .map(|(o, g)| Item::Text(o + vec2(x0, 0.0), g)),
            );
        }
        Block {
            size: vec2(self.w, self.y),
            items,
        }
    }
}

/// The readout: the clock line (place, lap, the total, the gap, the counts), what to do
/// next (`gold`: in the start's colour, for a run waiting to go), and the two bests.
fn readout_block(ctx: &egui::Context, r: &Readout, gold: bool) -> Block {
    let mut rows = Rows::default();
    let mut line = vec![(lay(ctx, r.place, BODY, TEXT), BODY)];
    if let Some(n) = r.lap {
        line.push((lay(ctx, &format!("lap {n}"), BODY, DIM), BODY));
    }
    line.push((lay(ctx, &r.clock, CLOCK, TEXT), CLOCK));
    if let Some(g) = r.gap {
        // (ahead in green, behind in orange; level reads "+0.0 s", as behind)
        let text = results::signed_s(g);
        let colour = if text.starts_with('−') {
            GREEN
        } else {
            ORANGE
        };
        line.push((lay(ctx, &text, BODY, colour), BODY));
    }
    if !r.counts.is_empty() {
        line.push((lay(ctx, &r.counts, SMALL, ORANGE), SMALL));
    }
    rows.row(line, 14.0, Across::Centre);
    let colour = if gold { GOLD } else { TEXT };
    rows.row(
        vec![(lay(ctx, &r.state, BODY, colour), BODY)],
        0.0,
        Across::Centre,
    );
    // A race's lines under it: a warning in orange, a record in gold.
    for n in &r.notes {
        let colour = if n.starts_with("OFF THE ROUTE")
            || n.starts_with(crate::course_run::ENDED)
            || n.contains("NOT A RECORD")
        {
            ORANGE
        } else if n.contains("RECORD") || n.contains("PERSONAL BEST") {
            GOLD
        } else {
            TEXT
        };
        rows.row(vec![(lay(ctx, n, BODY, colour), BODY)], 0.0, Across::Centre);
    }
    // The two bests as one column, their words one under the other.
    let bests: Vec<_> = (r.car_best.iter().chain(r.record.iter()))
        .map(|t| lay(ctx, t, SMALL, DIM))
        .collect();
    if !bests.is_empty() {
        rows.space(3.0);
        let column = bests.iter().map(|g| g.size().x).fold(0.0, f32::max);
        for g in bests {
            rows.row(vec![(g, SMALL)], 0.0, Across::Column(column));
        }
    }
    rows.finish().framed(vec2(14.0, 7.0), PANEL)
}

/// The yard's finish card and the visit's summary (read standing still): their least
/// width [pt]. Design choice, assumed: the spec's card, about 26 characters of its text.
const FULL_CARD_W: f32 = 340.0;
/// The lap card (read in a glance while the next lap runs): its least width [pt].
/// Design choice, assumed: "LAP 12" and its time with air between them.
const LAP_CARD_W: f32 = 230.0;

/// The text of a centred line: its words, then its figure.
fn joined(l: &CardLine, frac: f64) -> String {
    let r = l.right_at(frac);
    match (l.left.is_empty(), r.is_empty()) {
        (_, true) => l.left.clone(),
        (true, false) => r,
        (false, false) => format!("{}  {r}", l.left),
    }
}

/// How a card line is laid out.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    /// Words on the left, the figure on the right.
    Split,
    /// A label and its words in two columns (the bests at a card's foot).
    Columns,
    /// One centred text.
    Centred,
    Rule,
}

fn shape(l: &CardLine) -> Shape {
    match l.style {
        Style::Rule => Shape::Rule,
        Style::Plain | Style::Penalty | Style::Total => Shape::Split,
        Style::Head if l.value.is_some() => Shape::Split,
        Style::Note if l.value.is_none() && !l.left.is_empty() && !l.right.is_empty() => {
            Shape::Columns
        }
        _ => Shape::Centred,
    }
}

/// A card line's text sizes [pt]: its words' and its figure's.
fn sizes(l: &CardLine) -> (f32, f32) {
    match l.style {
        Style::Head if l.value.is_some() => (BODY + 2.0, BIG),
        Style::Total => (BODY + 2.0, BIG),
        Style::Verdict => (BODY + 2.0, BODY + 2.0),
        Style::Note => (SMALL, SMALL),
        _ => (BODY, BODY),
    }
}

/// A card `age` seconds old, at least `min_w` wide: its lines appear one by one and
/// their figures count up (`results::reveal`); `alpha` fades the whole card. Its width
/// is the whole card's from the first line on, so it only grows downwards.
fn card_block(ctx: &egui::Context, lines: &[CardLine], age: f64, min_w: f32, alpha: f32) -> Block {
    let c = |colour: Color32| colour.gamma_multiply(alpha);
    let width = |t: &str, size: f32| lay(ctx, t, size, DIM).size().x;
    let badge_w = |l: &CardLine| l.badge.map_or(0.0, |b| width(b, SMALL) + 14.0 + 12.0);
    // The whole card's widths, each line with its figure counted up.
    let label_w = lines
        .iter()
        .filter(|l| shape(l) == Shape::Columns)
        .map(|l| width(&l.left, SMALL) + 14.0)
        .fold(0.0, f32::max);
    let natural = |l: &CardLine| {
        let (ls, rs) = sizes(l);
        match shape(l) {
            Shape::Rule => 0.0,
            Shape::Columns => label_w + width(&l.right, rs),
            Shape::Centred => width(&joined(l, 1.0), ls),
            Shape::Split => width(&l.left, ls) + badge_w(l) + 28.0 + width(&l.right_at(1.0), rs),
        }
    };
    let w = lines.iter().map(natural).fold(min_w, f32::max);
    let mut items = Vec::new();
    let mut y = 0.0;
    let centred = |items: &mut Vec<Item>, g: Arc<egui::Galley>, y: f32, h: f32| {
        let at = vec2((w - g.size().x) / 2.0, y + (h - g.size().y) / 2.0);
        items.push(Item::Text(at, g));
    };
    let mut prize = false;
    let mut foot = false;
    for (l, frac) in results::reveal(lines, age) {
        let (ls, rs) = sizes(&l);
        prize |= l.style == Style::Verdict && !results::is_no_time(&l);
        // (a little air over the bests at the foot)
        if shape(&l) == Shape::Columns && !std::mem::replace(&mut foot, true) {
            y += 4.0;
        }
        match shape(&l) {
            Shape::Rule => {
                items.push(Item::Line(vec2(0.0, y + 4.0), vec2(w, y + 4.0), c(DIM)));
                y += 9.0;
            }
            Shape::Columns => {
                let g = lay(ctx, &l.left, ls, c(DIM));
                let h = g.size().y;
                items.push(Item::Text(vec2(0.0, y), g));
                let words = lay(ctx, &l.right, rs, c(TEXT));
                items.push(Item::Text(vec2(label_w, y), words));
                y += h + 1.0;
            }
            Shape::Centred if l.style == Style::Verdict => {
                // The prize pops: bigger as it lands, settling as its figure counts up
                // (its row keeps its height, so nothing under it moves).
                let colour = if results::is_no_time(&l) {
                    ORANGE
                } else {
                    GOLD
                };
                let pop = 1.0 + 0.3 * (1.0 - frac as f32);
                let h = lay(ctx, "X", ls, DIM).size().y + 6.0;
                let g = lay(ctx, &joined(&l, frac), ls * pop, c(colour));
                centred(&mut items, g, y, h);
                y += h;
            }
            Shape::Centred => {
                let colour = if matches!(l.style, Style::Head | Style::Next) { TEXT } else { DIM };
                let g = lay(ctx, &joined(&l, frac), ls, c(colour));
                let h = g.size().y + if l.style == Style::Head { 6.0 } else { 2.0 };
                centred(&mut items, g, y, h);
                y += h;
            }
            Shape::Split => {
                let (lc, rc) = match l.style {
                    Style::Penalty => (TEXT, ORANGE),
                    Style::Plain => (DIM, TEXT),
                    _ => (TEXT, TEXT),
                };
                let left = lay(ctx, &l.left, ls, c(lc));
                let right = lay(ctx, &l.right_at(frac), rs, c(rc));
                let h = left.size().y.max(right.size().y);
                // (on one baseline: the smaller words lifted, as in `Rows::row`)
                let left_y = y + h - left.size().y - (rs - ls).max(0.0) * DESCENT;
                let left_w = left.size().x;
                items.push(Item::Text(vec2(0.0, left_y), left));
                if let Some(b) = l.badge {
                    // The badge: a gold tablet with dark letters, beside the words.
                    let g = lay(ctx, b, SMALL, c(ON_GOLD));
                    let size = g.size() + vec2(14.0, 4.0);
                    let r = Rect::from_min_size(pos2(left_w + 12.0, y + (h - size.y) / 2.0), size);
                    items.push(Item::Fill(r, 6.0, c(GOLD)));
                    items.push(Item::Text(r.min.to_vec2() + vec2(7.0, 2.0), g));
                }
                let right_at = vec2(w - right.size().x, y + h - right.size().y);
                items.push(Item::Text(right_at, right));
                y += h + 2.0;
            }
        }
    }
    let mut b = Block {
        size: vec2(w, y),
        items,
    }
    .framed(vec2(16.0, 10.0), CARD.gamma_multiply(alpha));
    if prize {
        // A best or a record: the card is ringed in gold from the line that says so.
        let ring = Rect::from_min_size(Pos2::ZERO, b.size);
        b.items.push(Item::Ring(ring, 8.0, c(GOLD)));
    }
    b
}

/// The visit's laps at the right edge: number, total (a dash for a lap with no time),
/// the best in gold with its star. A best older than the rows under it stands first,
/// a thin rule under it.
fn list_block(ctx: &egui::Context, list: &[(u32, Option<f64>, bool)]) -> Block {
    let mut items = Vec::new();
    let head = lay(ctx, "LAPS", SMALL, DIM);
    let mut y = head.size().y + 4.0;
    items.push(Item::Text(Vec2::ZERO, head));
    // Columns: the number (right-aligned), the time, the star.
    let num_w = lay(ctx, "00", BODY, DIM).size().x;
    let time_x = num_w + 12.0;
    let star_x = time_x + lay(ctx, "00:00.0", BODY, DIM).size().x + 8.0;
    let w = star_x + lay(ctx, STAR, BODY, GOLD).size().x;
    for (k, (n, total, best)) in list.iter().enumerate() {
        let (num_c, time_c) = if *best { (GOLD, GOLD) } else { (DIM, TEXT) };
        let num = lay(ctx, &n.to_string(), BODY, num_c);
        let time = match total {
            Some(t) => lay(ctx, &crate::courses::clock_text(*t), BODY, time_c),
            None => lay(ctx, "—", BODY, DIM),
        };
        let h = num.size().y.max(time.size().y);
        items.push(Item::Text(vec2(num_w - num.size().x, y), num));
        items.push(Item::Text(vec2(time_x, y), time));
        if *best {
            items.push(Item::Text(vec2(star_x, y), lay(ctx, STAR, BODY, GOLD)));
        }
        y += h + 1.0;
        // (the best pinned above laps that do not follow it)
        if list.get(k + 1).is_some_and(|next| next.0 != n + 1) {
            items.push(Item::Line(vec2(0.0, y + 2.0), vec2(w, y + 2.0), DIM));
            y += 6.0;
        }
    }
    Block {
        size: vec2(w, y),
        items,
    }
    .framed(vec2(12.0, 8.0), PANEL)
}

/// The pop-ups under the readout: (text, rise, alpha, row). Each starts `POPUP_RISE`
/// under its row and floats up to it. (A row is a number with a fraction while the rows
/// close up under a pop-up that has gone.)
fn popups_block(ctx: &egui::Context, popups: &[(&str, f32, f32, f32)]) -> Block {
    let rows = popups.iter().map(|p| p.3 + 1.0).fold(0.0, f32::max);
    let galleys: Vec<_> = popups
        .iter()
        .map(|(t, _, a, _)| lay(ctx, t, BODY + 2.0, ORANGE.gamma_multiply(*a)))
        .collect();
    let pad = vec2(10.0, 2.0);
    let w = galleys
        .iter()
        .map(|g| g.size().x + 2.0 * pad.x)
        .fold(0.0, f32::max);
    let mut items = Vec::new();
    for (g, (_, rise, alpha, row)) in galleys.into_iter().zip(popups) {
        let size = g.size() + 2.0 * pad;
        let y = row * POPUP_ROW + POPUP_RISE - rise;
        let r = Rect::from_min_size(pos2((w - size.x) / 2.0, y), size);
        items.push(Item::Fill(r, 6.0, PANEL.gamma_multiply(*alpha)));
        items.push(Item::Text(r.min.to_vec2() + pad, g));
    }
    Block {
        size: vec2(w, rows * POPUP_ROW + POPUP_RISE),
        items,
    }
}

/// Whether the run HUD is left out: over a replay (`replaying`: the car shown is a
/// recorded one), since the readout is the live run's. Not under the name prompt's own
/// pause, which shows the pause point and asked for no replay: the readout and a card
/// showing stay under "Who's driving?".
/// Where the top of the run HUD goes on a `screen`, from `slot_top` (under the Bevy HUD's
/// top line): `places` of the readout, the pop-ups, the lap card and the summary (by
/// their `sizes`; `None`: not shown), and `below`, the first free height under the
/// column. The readout, the pop-ups and the summary stack in a centred column. The lap
/// card goes beside the readout, on its left (the minimap is on the right), its top
/// level with the readout's, so the loop's road ahead stays clear while it is driven;
/// on a screen too narrow for that (or where it would cover one of `avoid`, the touch
/// layer's corner buttons) it goes into the column under the pop-ups, as a summary does.
struct TopPlaces {
    places: [Option<Pos2>; 4],
    below: f32,
}

fn top_places(screen: Rect, slot_top: f32, sizes: [Option<Vec2>; 4], avoid: &[Rect]) -> TopPlaces {
    /// Kept clear at the screen's edge [pt] (as the lap list's inset).
    const EDGE: f32 = LIST_INSET;
    let [readout, popups, lap, summary] = sizes;
    let mid = screen.center().x;
    let mut y = slot_top + 2.0;
    let mut put = |s: Vec2| {
        let p = pos2(mid - s.x / 2.0, y);
        y += s.y + GAP;
        p
    };
    let r = readout.map(&mut put);
    let beside = match (r, lap) {
        (Some(r), Some(ls)) => {
            let p = pos2(r.x - GAP - ls.x, r.y);
            let rect = Rect::from_min_size(p, ls);
            (rect.left() >= screen.left() + EDGE && !avoid.iter().any(|a| a.intersects(rect)))
                .then_some(p)
        }
        _ => None,
    };
    let p = popups.map(&mut put);
    let l = beside.or_else(|| lap.map(&mut put));
    let s = summary.map(&mut put);
    TopPlaces {
        places: [r, p, l, s],
        below: y,
    }
}

fn over_replay(replaying: bool, prompt_open: bool) -> bool {
    replaying && !prompt_open
}

/// The start's first key for the readout's hint ("Y"; `None` when it has none).
fn start_key(keys: &crate::controls::keymap::KeyMap) -> Option<String> {
    keys.first(crate::controls::Function::StartRun)
}

/// Draws the run HUD for this frame.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_hud_ui(
    mut contexts: EguiContexts,
    mut runs: ResMut<Runs>,
    mut hud: ResMut<RunHud>,
    sim: Res<crate::SimRes>,
    rewind: Res<crate::replay::Rewind>,
    time: Res<Time<Real>>,
    flags: Res<crate::UiFlags>,
    slot: Query<
        (
            &crate::views::ViewId,
            &ComputedNode,
            &bevy::ui::UiGlobalTransform,
        ),
        With<crate::hud::RunSlot>,
    >,
    touch: Option<Res<crate::touch_view::TouchMode>>,
    prompt: Res<crate::name_prompt::NamePrompt>,
    wheel: Res<crate::wheel::WheelState>,
    course_map: Option<Res<crate::course_map::CourseMap>>,
) -> Result {
    let held = flags.paused || flags.frozen || rewind.active || prompt.is_open();
    hud.tick(time.delta_secs_f64(), held);
    let now = hud.now();
    let v = sim.0.cars[0].car.velocity();
    hud.frame(&mut runs, v.x.hypot(v.z), prompt.is_open());
    // (The map has the view to itself.)
    if course_map.is_some_and(|m| m.open) {
        return Ok(());
    }
    if over_replay(rewind.shown().is_some(), prompt.is_open()) {
        return Ok(());
    }
    let touch = touch.filter(|t| t.enabled);
    let on_touch = touch.is_some();
    let key = start_key(&wheel.keys);
    let readout =
        crate::course_run::readout(&runs, sim.0.cars[0].kind.key(), key.as_deref(), on_touch)
            .map(|r| hud.readout_shown(r))
            .filter(|_| !hud.try_card());
    let laps = runs.session.as_ref().filter(|s| !s.laps.is_empty());
    if readout.is_none() && laps.is_none() && !hud.showing() {
        return Ok(());
    }
    let ctx = contexts.ctx_mut()?.clone();
    let screen = ctx.content_rect();
    let layer = egui::LayerId::new(egui::Order::Background, egui::Id::new("run_hud"));
    let painter = ctx.layer_painter(layer);
    // The top column, from the place the first view's HUD keeps for it under its toasts.
    let ppp = ctx.pixels_per_point();
    let slot_top = slot
        .iter()
        .find(|s| *s.0 == crate::views::ViewId::FIRST)
        .map_or(56.0, |(_, node, at)| {
            (at.translation.y - node.size.y / 2.0) / ppp
        });
    let readout = readout.map(|r| {
        use crate::courses::Phase;
        let waiting =
            |r: &(usize, crate::courses::Run)| matches!(r.1.phase, Phase::Ready | Phase::Armed);
        readout_block(&ctx, &r, runs.run.as_ref().is_some_and(waiting))
    });
    let popups = hud.popup_rows(now);
    let popups = (!popups.is_empty()).then(|| popups_block(&ctx, &popups));
    let lap = hud.lap.as_ref().map(|c| {
        let age = hud.card_age(c, now);
        let alpha = hud.card_alpha(age, LAP_CARD_S);
        card_block(&ctx, &c.lines, age, LAP_CARD_W, alpha)
    });
    let summary = hud.summary.as_ref().map(|c| {
        let age = hud.card_age(c, now);
        let alpha = hud.card_alpha(age, SUMMARY_S);
        card_block(&ctx, &c.lines, age, FULL_CARD_W, alpha)
    });
    // (On the touch layer the corner buttons, top left and right, are kept clear.)
    let avoid: Vec<Rect> = touch.as_ref().map_or(Vec::new(), |t| {
        let size = bevy::math::Vec2::new(screen.width(), screen.height());
        crate::touch::layout(size, t.insets, false)
            .buttons
            .iter()
            .map(|(_, r)| Rect::from_min_max(pos2(r.min.x, r.min.y), pos2(r.max.x, r.max.y)))
            .collect()
    });
    let size = |b: &Option<Block>| b.as_ref().map(|b| b.size);
    let at = top_places(
        screen,
        slot_top,
        [size(&readout), size(&popups), size(&lap), size(&summary)],
        &avoid,
    );
    let y = at.below;
    for (b, p) in [readout, popups, lap, summary].into_iter().zip(at.places) {
        if let (Some(b), Some(p)) = (b, p) {
            b.paint(&painter, p);
        }
    }
    let mid = screen.center().x;
    // The yard's finish card: higher in the middle, under whatever the column holds.
    if let Some(c) = &hud.finish {
        let age = hud.card_age(c, now);
        let alpha = if c.a_try { 1.0 } else { hud.card_alpha(age, CARD_MAX_S) };
        let b = card_block(&ctx, &c.lines, age, FULL_CARD_W, alpha);
        let top = if c.a_try { y } else { (screen.top() + FINISH_TOP * screen.height()).max(y) };
        b.paint(&painter, pos2(mid - b.size.x / 2.0, top));
    }
    // The visit's laps, at the right edge; on the touch layer over its right-hand
    // controls, its bottom a gap above the handbrake bar.
    if let Some(s) = laps {
        let b = list_block(&ctx, &s.list());
        let at = match &touch {
            Some(t) => {
                let size = bevy::math::Vec2::new(screen.width(), screen.height());
                let bar = crate::touch::layout(size, t.insets, false).handbrake;
                pos2(
                    bar.max.x - b.size.x,
                    bar.min.y - crate::touch::PEDAL_GAP - b.size.y,
                )
            }
            None => pos2(
                screen.right() - LIST_INSET - b.size.x,
                screen.center().y - b.size.y / 2.0,
            ),
        };
        b.paint(&painter, at);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::courses::{Penalty, Place};

    /// A replay hides the run HUD; the name prompt's own pause does not.
    #[test]
    fn the_hud_stays_under_the_name_prompt() {
        assert!(!over_replay(false, false), "driving");
        assert!(over_replay(true, false), "paused or replaying");
        assert!(!over_replay(true, true), "the prompt's pause");
        assert!(!over_replay(false, true));
    }

    #[test]
    fn popups_rise_and_fade() {
        assert_eq!(popup_look(0.0), Some((0.0, 1.0)));
        let (r, a) = popup_look(0.9).unwrap();
        assert!(r > 0.0 && r < POPUP_RISE && a == 1.0, "full until 0.9 s");
        let (r, a) = popup_look(1.2).unwrap();
        assert!(r > 0.0 && r < POPUP_RISE && a < 1.0 && a > 0.0);
        let (r, a) = popup_look(POPUP_S).unwrap();
        assert!(
            (r - POPUP_RISE).abs() < 1e-4 && a.abs() < 1e-4,
            "risen and gone"
        );
        assert_eq!(popup_look(POPUP_S + 0.01), None);
        assert_eq!(popup_look(-0.1), None, "not before it is born");
    }

    #[test]
    fn the_finish_card_leaves_when_driven_off() {
        assert!(!card_closes(2.0, 3.0, false));
        assert!(card_closes(5.0, 2.0, true));
        assert!(!card_closes(5.0, 0.5, true));
        assert!(card_closes(CARD_MAX_S + 0.1, 0.0, true));
        assert!(card_closes(CARD_MAX_S + 0.1, 0.0, false));
        // A card fades out at the end of its time.
        assert_eq!(card_alpha(0.0, LAP_CARD_S), 1.0);
        assert_eq!(card_alpha(LAP_CARD_S - CARD_FADE_S, LAP_CARD_S), 1.0);
        let a = card_alpha(LAP_CARD_S - CARD_FADE_S / 2.0, LAP_CARD_S);
        assert!((a - 0.5).abs() < 1e-6);
        assert_eq!(card_alpha(LAP_CARD_S + 1.0, LAP_CARD_S), 0.0);
    }

    /// A try's card: crossed at speed it is still there, and there as long as the car stands; driving off
    /// closes it, and so does the map (`HudEvent::Clear`). One that never stops has it for its time.
    #[test]
    fn a_try_s_card_waits_for_the_driver() {
        let mut h = RunHud::default();
        h.take([HudEvent::Try(card("t"))], 0.0);
        h.expire(5.0, 30.0);
        assert!(h.try_card(), "at speed past the finish");
        h.expire(10.0, 0.0);
        h.expire(500.0, 0.5);
        assert!(h.try_card(), "it stands");
        h.expire(501.0, CARD_OFF_SPEED + 1.0);
        assert!(!h.try_card(), "driven off");
        h.take([HudEvent::Try(card("t"))], 0.0);
        h.expire(CARD_MAX_S + 0.1, 30.0);
        assert!(!h.try_card(), "never stopped");
        h.take([HudEvent::Try(card("t")), HudEvent::Clear], 0.0);
        assert!(!h.try_card());
    }

    /// A card of two lines, the first reading `text`.
    fn card(text: &str) -> Vec<CardLine> {
        let lap = crate::laps::Lap {
            n: 1,
            driving: 60.0,
            counts: Default::default(),
            skipped: 0,
            splits: vec![],
        };
        let mut c = results::lap_card(Place::Circuit, &lap, results::LapTag::None);
        c[0].left = text.to_string();
        c
    }

    /// A pause (an ordinary one, a replay, the name prompt) holds the HUD's clock: a
    /// finish card paused over for 20 s is still there on resume, as old as it was.
    #[test]
    fn a_pause_holds_the_cards_and_popups() {
        let mut h = RunHud::default();
        h.tick(5.0, false);
        let t0 = h.now();
        h.take(
            [
                HudEvent::Finish(card("f")),
                HudEvent::Penalty(Penalty::Cone),
            ],
            t0,
        );
        h.tick(0.5, false);
        h.expire(h.now(), 0.0);
        let age = h.card_age(h.finish.as_ref().unwrap(), h.now());
        assert!((age - 0.5).abs() < 1e-9);
        let rows = h.popup_rows(h.now()).len();
        assert_eq!(rows, 1);
        // Paused for 20 s of real time (more than `CARD_MAX_S`), frame by frame.
        for _ in 0..1200 {
            h.tick(1.0 / 60.0, true);
            h.expire(h.now(), 0.0);
        }
        let card = h.finish.as_ref().expect("the card is still showing");
        assert_eq!(h.card_age(card, h.now()), age, "as old as before the pause");
        assert_eq!(h.popup_rows(h.now()).len(), 1, "the pop-up too");
        // Resumed: it goes on from there, with the time it had left.
        h.tick(0.25, false);
        h.expire(h.now(), 0.0);
        let card = h.finish.as_ref().unwrap();
        assert!((h.card_age(card, h.now()) - (age + 0.25)).abs() < 1e-9);
        h.tick(CARD_MAX_S - age - 0.25 - 0.1, false);
        h.expire(h.now(), 0.0);
        assert!(h.finish.is_some(), "its whole time, less the pause");
        h.tick(0.2, false);
        h.expire(h.now(), 0.0);
        assert!(h.finish.is_none());
    }

    /// Nothing expires while the HUD is held (a pause, a replay, the prompt): a finish card
    /// shown whole is not closed by the car's speed then (a replay moves the car); it
    /// closes on the first frame the game runs again.
    #[test]
    fn nothing_expires_while_held() {
        let mut h = RunHud::default();
        let lines = card("f");
        let whole = results::reveal_s(lines.len()) + 0.1;
        h.take([HudEvent::Finish(lines)], 0.0);
        h.tick(whole, false);
        h.expire(h.now(), 0.0);
        assert!(h.finish.is_some(), "standing: it stays");
        h.tick(1.0 / 60.0, true);
        h.expire(h.now(), CARD_OFF_SPEED + 10.0);
        assert!(h.finish.is_some(), "held: the speed does not close it");
        // (Not even past its longest time, the clock standing.)
        h.expire(h.now() + CARD_MAX_S, CARD_OFF_SPEED + 10.0);
        assert!(h.finish.is_some());
        h.tick(1.0 / 60.0, false);
        h.expire(h.now(), CARD_OFF_SPEED + 10.0);
        assert!(h.finish.is_none(), "running again: driven off, gone");
    }

    /// The readout's hint names the start's first key as the Keyboard tab has it.
    #[test]
    fn the_hint_names_the_start_key() {
        use crate::controls::Function;
        use crate::controls::keymap::KeyMap;
        let mut m = KeyMap::default();
        assert_eq!(start_key(&m).as_deref(), Some("Y"));
        m.clear(Function::StartRun, 0).unwrap();
        assert_eq!(start_key(&m), None);
        m.take_over(Function::StartRun, 0, bevy::prelude::KeyCode::KeyZ)
            .unwrap();
        assert_eq!(start_key(&m).as_deref(), Some("Z"));
    }

    /// While a card with the two best lines shows (the yard's finish card, the visit's
    /// summary), the readout leaves its own out; they are back when the card closes.
    #[test]
    fn the_readout_leaves_the_bests_to_a_card_that_has_them() {
        let r = Readout {
            place: "TEST YARD",
            lap: None,
            clock: "1:47.3".into(),
            gap: None,
            counts: String::new(),
            state: "finished".into(),
            car_best: Some("car best  1:47.3".into()),
            record: Some("record    1:39.0".into()),
            notes: Vec::new(),
        };
        let mut h = RunHud::default();
        assert_eq!(h.readout_shown(r.clone()), r, "no card: all of it");
        h.take([HudEvent::Lap(card("a"))], 0.0);
        assert_eq!(
            h.readout_shown(r.clone()),
            r,
            "a lap card has no best lines"
        );
        for e in [HudEvent::Finish(card("f")), HudEvent::Summary(card("s"))] {
            let mut h = RunHud::default();
            h.take([e], 0.0);
            let shown = h.readout_shown(r.clone());
            assert_eq!((shown.car_best, shown.record), (None, None));
            assert_eq!(
                (shown.clock.as_str(), shown.state.as_str()),
                ("1:47.3", "finished")
            );
            // The card closed: the lines are back.
            h.take([HudEvent::Clear], 1.0);
            assert_eq!(h.readout_shown(r.clone()), r);
        }
        // (A card gone by its time, too.)
        h.take([HudEvent::Summary(card("s"))], 0.0);
        h.expire(SUMMARY_S + 0.1, 0.0);
        assert_eq!(h.readout_shown(r.clone()), r);
    }

    #[test]
    fn the_hud_takes_events_and_lets_them_go() {
        let mut h = RunHud::default();
        assert!(!h.showing());
        h.take(
            [
                HudEvent::Penalty(Penalty::Cone),
                HudEvent::Finish(card("f")),
                HudEvent::Lap(card("a")),
                HudEvent::Lap(card("b")),
                HudEvent::Summary(card("s")),
            ],
            10.0,
        );
        assert!(h.showing());
        assert_eq!(h.popups.len(), 1);
        assert_eq!(h.popups[0].text, "CONE +2 s");
        assert_eq!(
            h.lap.as_ref().unwrap().lines[0].left,
            "b",
            "the newer lap card"
        );
        assert!(h.finish.is_some() && h.summary.is_some());
        // Each goes after its own time; the finish card stays while the car stands.
        h.expire(10.0 + POPUP_S + POPUP_CLOSE_S + 0.01, 0.0);
        assert!(h.popups.is_empty());
        assert!(h.lap.is_some());
        h.expire(10.0 + LAP_CARD_S + 0.01, 0.0);
        assert!(h.lap.is_none() && h.summary.is_some() && h.finish.is_some());
        h.expire(10.0 + SUMMARY_S + 0.01, 0.0);
        assert!(h.summary.is_none() && h.finish.is_some());
        // Driven off once it was shown whole: gone.
        h.expire(10.0 + SUMMARY_S + 0.02, CARD_OFF_SPEED + 0.1);
        assert!(h.finish.is_none());
        assert!(!h.showing());
        // Not shown whole yet: driving does not close it.
        h.take([HudEvent::Finish(card("f"))], 50.0);
        h.expire(50.1, 5.0);
        assert!(h.finish.is_some());
        h.expire(50.0 + CARD_MAX_S + 0.1, 0.0);
        assert!(h.finish.is_none());
        // A start or restart clears the cards before it, not the ones after it.
        h.take(
            [
                HudEvent::Finish(card("f")),
                HudEvent::Lap(card("a")),
                HudEvent::Summary(card("old")),
                HudEvent::Clear,
                HudEvent::Summary(card("new")),
            ],
            60.0,
        );
        assert!(h.finish.is_none() && h.lap.is_none());
        assert_eq!(h.summary.as_ref().unwrap().lines[0].left, "new");
        // The prompt opening closes the finish card only.
        h.take([HudEvent::Finish(card("f"))], 61.0);
        h.close_finish();
        assert!(h.finish.is_none() && h.summary.is_some());
        // Pinned for a picture: nothing expires, the ages are the pinned ones.
        h.pinned = Some((0.4, 99.0));
        h.take([HudEvent::Penalty(Penalty::Over)], 62.0);
        h.expire(1000.0, 50.0);
        assert!(h.summary.is_some() && h.popups.len() == 1);
        assert_eq!(h.popup_age(&h.popups[0], 1000.0), 0.4);
        assert_eq!(h.popup_rows(1000.0).len(), 1);
        assert_eq!(h.card_age(h.summary.as_ref().unwrap(), 1000.0), 99.0);
        assert_eq!(h.card_alpha(99.0, SUMMARY_S), 1.0);
    }

    #[test]
    fn popups_stack_and_close_up() {
        let mut h = RunHud::default();
        let pen = |n| HudEvent::Penalty(Penalty::Missed(n));
        h.take([pen(1)], 0.0);
        h.take([pen(2)], 0.5);
        let rows = |h: &RunHud, t: f64| -> Vec<(String, f32)> {
            h.popup_rows(t)
                .iter()
                .map(|p| (p.0[..1].to_string(), p.3))
                .collect()
        };
        // The newer below the older.
        assert_eq!(rows(&h, 0.6), vec![("G".into(), 0.0), ("2".into(), 1.0)]);
        // The first gone: the second closes up to its row over `POPUP_CLOSE_S`, no jump.
        let half = rows(&h, POPUP_S + POPUP_CLOSE_S / 2.0);
        assert_eq!(half.len(), 1);
        assert!((half[0].1 - 0.5).abs() < 1e-4, "{half:?}");
        let closed = rows(&h, POPUP_S + POPUP_CLOSE_S);
        assert!(closed.len() == 1 && closed[0].1.abs() < 1e-4, "{closed:?}");
        h.expire(POPUP_S + POPUP_CLOSE_S + 0.01, 0.0);
        assert_eq!(h.popups.len(), 1);
        // Never more than `POPUPS_MAX` showing: one more and the oldest goes at once.
        let mut h = RunHud::default();
        for k in 0..5u32 {
            h.take([pen(k + 1)], 0.1 * k as f64);
            assert!(h.popup_rows(0.1 * k as f64).len() <= POPUPS_MAX);
        }
        let now = rows(&h, 0.4);
        assert_eq!(
            now.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
            vec!["3", "4", "5"]
        );
        // Whatever the moment, the ones showing are a row or more apart, top to bottom:
        // an older one is above and has risen further, so they never overlap.
        for step in 0..60 {
            let t = 0.4 + step as f64 * 0.05;
            let r = h.popup_rows(t);
            for w in r.windows(2) {
                let y = |p: &(&str, f32, f32, f32)| p.3 * POPUP_ROW - p.1;
                assert!(y(&w[1]) - y(&w[0]) >= POPUP_ROW - 1e-3, "at {t}: {r:?}");
            }
        }
    }

    /// An egui context with the game's fonts (as `drawer` sets them up: the HUD's Fira
    /// Mono first, egui's own after it), after a first pass.
    fn ctx() -> egui::Context {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "fira".into(),
            std::sync::Arc::new(egui::FontData::from_static(bevy::text::DEFAULT_FONT_DATA)),
        );
        for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts
                .families
                .entry(fam)
                .or_default()
                .insert(0, "fira".into());
        }
        ctx.set_fonts(fonts);
        let _ = ctx.run_ui(Default::default(), |_| {});
        ctx
    }

    /// Every character the run HUD can draw is in the font it draws with: no empty
    /// boxes for the dash, the dot, the minus or the star.
    #[test]
    fn the_run_hud_s_characters_are_in_the_fonts() {
        let ctx = ctx();
        let mut text = format!("—·−{STAR}+:.!()0123456789 abcdefghijklmnopqrstuvwxyzù");
        text.push_str(&text.to_uppercase());
        for size in [BODY, BODY + 2.0, CLOCK, SMALL, BIG] {
            let font = egui::FontId::proportional(size);
            for c in text.chars() {
                assert!(
                    ctx.fonts_mut(|f| f.has_glyph(&font, c)),
                    "{c:?} in {font:?}"
                );
            }
        }
    }

    fn texts(b: &Block) -> Vec<(Rect, String)> {
        b.items
            .iter()
            .filter_map(|i| match i {
                Item::Text(o, g) => Some((
                    Rect::from_min_size(o.to_pos2(), g.size()),
                    g.text().to_string(),
                )),
                _ => None,
            })
            .collect()
    }

    /// No two texts of a block overlap, and all lie inside it.
    fn tidy(b: &Block, what: &str) {
        let t = texts(b);
        let whole = Rect::from_min_size(Pos2::ZERO, b.size).expand(0.5);
        for (i, (r, s)) in t.iter().enumerate() {
            assert!(
                whole.contains_rect(*r),
                "{what}: '{s}' {r:?} outside {:?}",
                b.size
            );
            for (q, u) in &t[i + 1..] {
                // (a point of slack: rows touch)
                assert!(
                    !r.shrink(1.0).intersects(q.shrink(1.0)),
                    "{what}: '{s}' {r:?} over '{u}' {q:?}"
                );
            }
        }
    }

    #[test]
    fn the_readout_is_laid_out_tidily() {
        let ctx = ctx();
        let r = Readout {
            place: "SCRUB LOOP",
            lap: Some(12),
            clock: "10:04.0".into(),
            gap: Some(-0.6),
            counts: "cones 2 · gates 1 · over 1".into(),
            state: "next: SAND BERM".into(),
            car_best: Some("car best  1:47.3 · Anna · la Piera · 17 Dec".into()),
            record: Some("record    1:39.0 · WWWWWWWWWWWW · il Camoscio · 12 Dec".into()),
            notes: Vec::new(),
        };
        let b = readout_block(&ctx, &r, false);
        tidy(&b, "readout");
        let t = texts(&b);
        // One clock line: place, lap, clock, gap and counts side by side, in that order.
        let at = |s: &str| t.iter().find(|x| x.1 == s).unwrap().0;
        let order = [
            "SCRUB LOOP",
            "lap 12",
            "10:04.0",
            "−0.6 s",
            "cones 2 · gates 1 · over 1",
        ];
        for w in order.windows(2) {
            let (a, b) = (at(w[0]), at(w[1]));
            assert!(a.right() < b.left(), "{w:?}");
            assert!(a.bottom() > b.top() && b.bottom() > a.top(), "{w:?}");
        }
        // The bests' words one under the other.
        assert_eq!(
            at(r.car_best.as_ref().unwrap()).left(),
            at(r.record.as_ref().unwrap()).left()
        );
        // The least there is: place, clock, state.
        let bare = Readout {
            lap: None,
            gap: None,
            counts: String::new(),
            car_best: None,
            record: None,
            ..r
        };
        let small = readout_block(&ctx, &bare, true);
        tidy(&small, "bare readout");
        assert!(small.size.x < b.size.x && small.size.y < b.size.y);
    }

    #[test]
    fn the_cards_are_laid_out_tidily() {
        use crate::courses::{Best, Counts, Finish, Place};
        let ctx = ctx();
        let best = |t: f64, name: &str| Best {
            total: Some(t),
            driving: Some(t),
            counts: Some(Counts::default()),
            name: Some(name.into()),
            date: Some("2026-12-17".into()),
            furthest: 9,
        };
        let rec = ("camoscio".to_string(), best(99.0, "WWWWWWWWWWWW"));
        let cases = [
            (Counts::default(), 0),
            (
                Counts {
                    cones: 12,
                    missed: 3,
                    over: 1,
                    resets: 0,
                    road_resets: 0,
                },
                0,
            ),
            (
                Counts {
                    cones: 0,
                    missed: 1,
                    over: 0,
                    resets: 0,
                    road_resets: 0,
                },
                2,
            ),
        ];
        for (counts, skipped) in cases {
            let f = Finish {
                driving: 74.3,
                counts,
                skipped,
                name: Some("Anna".into()),
                date: Some("2026-12-17".into()),
            };
            let before = best(120.0, "Anna");
            let v = results::verdict(&before, Some(&rec), &f);
            let lines = results::finish_card(Place::Yard, "piera", &f, &v, &before, Some(&rec));
            let whole = card_block(&ctx, &lines, 100.0, FULL_CARD_W, 1.0);
            tidy(&whole, "finish card");
            // It only grows downwards as its lines appear: the width is there at once.
            let mut last = 0.0;
            for k in 0..lines.len() {
                let age = k as f64 * results::LINE_S + 0.01;
                let part = card_block(&ctx, &lines, age, FULL_CARD_W, 1.0);
                assert_eq!(part.size.x, whole.size.x, "line {k}");
                assert!(part.size.y > last, "line {k}");
                last = part.size.y;
            }
        }
        let lap = crate::laps::Lap {
            n: 14,
            driving: 599.2,
            counts: Counts {
                cones: 2,
                missed: 1,
                over: 1,
                resets: 0,
                road_resets: 0,
            },
            skipped: 0,
            splits: vec![],
        };
        let lines = results::lap_card(
            crate::courses::Place::Circuit,
            &lap,
            results::LapTag::Record { gain: Some(12.3) },
        );
        let b = card_block(&ctx, &lines, 100.0, LAP_CARD_W, 1.0);
        tidy(&b, "lap card");
        // A prize rings the card in gold, from the line that says so; no time does not.
        let ringed = |b: &Block| b.items.iter().any(|i| matches!(i, Item::Ring(..)));
        assert!(ringed(&b));
        assert!(!ringed(&card_block(&ctx, &lines, 0.1, LAP_CARD_W, 1.0)));
        let none = results::lap_card(
            crate::courses::Place::Circuit,
            &lap,
            results::LapTag::NoTime { skipped: 1 },
        );
        assert!(!ringed(&card_block(&ctx, &none, 100.0, LAP_CARD_W, 1.0)));
        // The lap list: one star, a lap with no time, the pinned best ruled off.
        let list = [
            (1, Some(30.0), true),
            (4, Some(61.0), false),
            (5, None, false),
        ];
        let b = list_block(&ctx, &list);
        tidy(&b, "lap list");
        let t = texts(&b);
        assert_eq!(t.iter().filter(|x| x.1 == STAR).count(), 1);
        assert!(t.iter().any(|x| x.1 == "—"), "a lap with no time");
        let rules = b.items.iter().filter(|i| matches!(i, Item::Line(..)));
        assert_eq!(rules.count(), 1);
        // Pop-ups: each in its row.
        let p = popups_block(
            &ctx,
            &[
                ("GATE MISSED +10 s", 12.0, 1.0, 0.0),
                ("CONE +2 s", 0.0, 1.0, 1.0),
            ],
        );
        tidy(&p, "pop-ups");
    }

    /// On the loop the lap card sits beside the four-line readout, in its band: nothing
    /// under the readout but the pop-ups, so the road ahead stays clear. Nothing overlaps;
    /// on a narrow screen it goes back into the column.
    #[test]
    fn the_lap_card_sits_beside_the_readout() {
        use crate::courses::Counts;
        let ctx = ctx();
        let r = Readout {
            place: "SCRUB LOOP",
            lap: Some(6),
            clock: "0:25.4".into(),
            gap: Some(-0.6),
            counts: "cones 1".into(),
            state: "next: HILL 30%".into(),
            car_best: Some("car best  0:58.9 · Anna · il Camoscio · 15 Dec".into()),
            record: Some("record    0:55.2 · Bo · la Piera · 12 Dec".into()),
            notes: Vec::new(),
        };
        let readout = readout_block(&ctx, &r, false);
        let popups = popups_block(&ctx, &[("CONE +2 s", 0.0, 1.0, 0.0)]);
        let lap = |counts, tag| {
            let l = crate::laps::Lap {
                n: 14,
                driving: 61.2,
                counts,
                skipped: 0,
                splits: vec![],
            };
            card_block(
                &ctx,
                &results::lap_card(Place::Circuit, &l, tag),
                100.0,
                LAP_CARD_W,
                1.0,
            )
        };
        let laps = [
            lap(Counts::default(), results::LapTag::VisitBest { gain: 0.7 }),
            lap(
                Counts {
                    cones: 2,
                    missed: 1,
                    over: 1,
                    resets: 0,
                    road_resets: 0,
                },
                results::LapTag::Record { gain: Some(12.3) },
            ),
        ];
        let rect = |p: Option<Pos2>, b: &Block| Rect::from_min_size(p.unwrap(), b.size);
        for lap in &laps {
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 900.0));
            let sizes = [Some(readout.size), Some(popups.size), Some(lap.size), None];
            let at = top_places(screen, 56.0, sizes, &[]);
            let (ro, po, la) = (
                rect(at.places[0], &readout),
                rect(at.places[1], &popups),
                rect(at.places[2], lap),
            );
            assert!(la.bottom() <= ro.bottom(), "{la:?} under {ro:?}");
            assert!(
                la.top() >= ro.top() && la.right() < ro.left(),
                "{la:?} {ro:?}"
            );
            assert!(screen.shrink(LIST_INSET - 0.5).contains_rect(la), "{la:?}");
            assert!(!la.intersects(po) && !ro.intersects(po));
            // The column under the readout: only the pop-ups.
            assert!((at.below - (po.bottom() + GAP)).abs() < 1e-3);
            // A screen too narrow for it: back in the column, under the pop-ups.
            let narrow = Rect::from_min_size(Pos2::ZERO, vec2(ro.width() + 40.0, 900.0));
            let at = top_places(narrow, 56.0, sizes, &[]);
            let (ro, po, la) = (
                rect(at.places[0], &readout),
                rect(at.places[1], &popups),
                rect(at.places[2], lap),
            );
            assert!(la.top() >= po.bottom() && po.top() >= ro.bottom(), "{la:?}");
            // A touch corner button where it would go: the column too.
            let button = Rect::from_min_size(pos2(LIST_INSET, 40.0), vec2(80.0, 80.0));
            let at = top_places(screen, 56.0, sizes, &[button]);
            assert!(!rect(at.places[2], lap).intersects(button));
        }
    }
}
