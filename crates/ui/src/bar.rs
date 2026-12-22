//! The suggestion bar: 3 suggestions, expandable to 9 (3×3).
//!
//! Collapsed, the best suggestion sits in the middle: [2] [1] [3].
//! Expanded, extra rows grow away from the text you are typing, so the
//! first row always stays next to your cursor. When the typed word is new
//! to Mismari, an "+ Add" row sits on the far side too.

use tiny_skia::Pixmap;

use crate::draw::{self, RectF};
use crate::fonts::Fonts;
use crate::{forged, pixel};
use crate::theme::{Rgba, Theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// Suggestion by rank (0 = best).
    Word(usize),
    Expand,
    /// Add the typed word to your words.
    Add,
}

#[derive(Debug, Clone)]
pub struct Cell {
    pub rect: RectF,
    pub rank: usize,
}

#[derive(Debug, Clone)]
pub struct BarLayout {
    /// Full window size, including the margin for outline, snow and shadow.
    pub width: u32,
    pub height: u32,
    /// The visible bar inside the window.
    pub body: RectF,
    pub cells: Vec<Cell>,
    pub expand: Option<RectF>,
    pub add: Option<RectF>,
    pub add_label: Option<String>,
    pub add_note: Option<RectF>,
    pub expanded: bool,
    pub primary_at_bottom: bool,
    pub scale: f32,
    pub primary_row: RectF,
    /// y of the dashed line between the first row and the rest, if any.
    pub divider_y: Option<f32>,
}

impl BarLayout {
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        if let Some(e) = self.expand {
            if e.contains(x, y) {
                return Some(Hit::Expand);
            }
        }
        if let Some(a) = self.add {
            if a.contains(x, y) {
                return Some(Hit::Add);
            }
        }
        self.cells.iter().find(|c| c.rect.contains(x, y)).map(|c| Hit::Word(c.rank))
    }

    /// How many suggestions are on screen (Alt+n only picks visible ones).
    pub fn visible_count(&self) -> usize {
        self.cells.len()
    }
}

struct Metrics {
    margin: f32,
    outline: f32,
    band: f32,
    cap: f32,
    pad: f32,
    drop: f32,
    chip_h: f32,
    gap: f32,
    hint_left: f32,
    side: f32,
}

fn metrics(theme: &Theme, fonts: &Fonts, s: f32) -> Metrics {
    let c = &theme.chip;
    let b = &theme.bar;
    let chip_h = (c.height * s).round();
    let gap = (c.gap * s).round();
    let pad = (b.padding * s).round();
    if theme.is_forged() {
        let d = s * b.detail.clamp(0.3, 3.0);
        let outline = (b.outline_width * s).max(1.0);
        let hint_w = draw::measure(&fonts.hint, c.hint_size * s, "9");
        let hint_left = if c.show_hints { (hint_w + 6.0 * d + c.text_padding * s * 0.8).round() } else { (c.text_padding * s).round() };
        let shadow = if b.shadow { b.shadow_size * 1.3 * s } else { 0.0 };
        let glow = if c.best_glow.3 > 0 || c.expand_glow.3 > 0 { 8.0 * s } else { 0.0 };
        return Metrics {
            margin: (outline + shadow.max(9.0 * d).max(glow) + 2.0).ceil(),
            outline,
            band: (b.stripe_height * s).round(),
            cap: if b.end_caps.3 > 0 { (12.0 * d).round() } else { 0.0 },
            pad,
            drop: 0.0,
            chip_h,
            gap,
            hint_left,
            side: (c.text_padding * s).round(),
        };
    }
    if theme.is_pixel() {
        let d = s * b.detail.clamp(0.3, 3.0);
        let outline = (b.outline_width * s).round();
        let snow = if b.snow_cap { (12.0 * d).round() } else { 0.0 };
        let pennant = if b.pennants.3 > 0 { (6.0 * d).round() } else { 0.0 };
        let hint_w = draw::measure(hint_font(theme, fonts), c.hint_size * s, "9");
        let hint_left = if c.show_hints { (hint_w + 6.0 * d + c.text_padding * s * 0.8).round() } else { (c.text_padding * s).round() };
        Metrics {
            margin: outline + snow + 2.0,
            outline,
            band: (b.stripe_height * s).round() + pennant,
            cap: if b.end_caps.3 > 0 { (10.0 * d).round() } else { 0.0 },
            pad,
            drop: (c.drop * s).round(),
            chip_h,
            gap,
            hint_left,
            side: (c.text_padding * s).round(),
        }
    } else {
        let margin = (if b.shadow { b.shadow_size * 1.3 } else { 0.0 } * s + 1.0).ceil();
        let hint_room = if c.show_hints { draw::measure(&fonts.regular, c.hint_size * s, "9") + 10.0 * s } else { 0.0 };
        let side = (c.text_padding * s).max(hint_room);
        Metrics { margin, outline: 0.0, band: 0.0, cap: 0.0, pad, drop: 0.0, chip_h, gap, hint_left: side, side }
    }
}

fn hint_font<'a>(_theme: &Theme, fonts: &'a Fonts) -> &'a ab_glyph::FontArc {
    &fonts.hint
}

fn add_text(word: &str) -> String {
    format!("+ Add \u{201c}{word}\u{201d}")
}

const NOTE: &str = "not in your words yet";

#[derive(Clone, Copy)]
enum Slot {
    Primary,
    Extra(usize),
    Add,
}

pub fn layout(
    theme: &Theme,
    fonts: &Fonts,
    scale: f32,
    words: &[String],
    expanded: bool,
    primary_at_bottom: bool,
    add_word: Option<&str>,
) -> BarLayout {
    let s = scale;
    let c = &theme.chip;
    let mt = metrics(theme, fonts, s);
    let n = words.len().min(9);
    let has_more = n > 3;
    let expanded = expanded && has_more;
    let cols = n.clamp(1, 3);

    let px = theme.font.size * s;
    let widest = words[..n]
        .iter()
        .enumerate()
        .map(|(rank, w)| {
            let f = if rank == 0 && c.best_bold { &fonts.bold } else { &fonts.regular };
            draw::measure(f, px, w)
        })
        .fold(0.0_f32, f32::max);
    let chip_w = (widest + mt.hint_left + mt.side).clamp(c.min_width * s, c.max_width.max(c.min_width) * s).ceil();
    let expand_w = if has_more { if theme.is_pixel() || theme.is_forged() { (mt.chip_h * 0.85).round() } else { mt.chip_h } } else { 0.0 };
    let row_w = if n == 0 { 0.0 } else { cols as f32 * chip_w + (cols as f32 - 1.0) * mt.gap + if has_more { mt.gap + expand_w } else { 0.0 } };

    let add_px = px * 0.85;
    let add_h = (mt.chip_h * 0.82).round();
    let add_label = add_word.map(add_text);
    let add_w = add_label.as_ref().map(|t| (draw::measure(&fonts.regular, add_px, t) + 20.0 * s).ceil()).unwrap_or(0.0);
    let note_w = (draw::measure(&fonts.regular, add_px * 0.9, NOTE) + 10.0 * s).ceil();
    let show_note = add_label.is_some() && add_w + note_w <= row_w.max(add_w);
    let content_w = row_w.max(add_w).max(if n == 0 { add_w + note_w } else { 0.0 });
    let body_w = (content_w + 2.0 * mt.pad + 2.0 * mt.cap).ceil();

    let extra_rows = if expanded { (n - 3).div_ceil(3) } else { 0 };
    let mut slots: Vec<Slot> = Vec::new();
    if n > 0 {
        slots.push(Slot::Primary);
    }
    for r in 0..extra_rows {
        slots.push(Slot::Extra(r));
    }
    if add_label.is_some() {
        slots.push(Slot::Add);
    }
    if primary_at_bottom {
        slots.reverse();
    }

    let m = mt.margin;
    let left = m + mt.cap + mt.pad;
    let mut y = m + mt.band + mt.pad;
    let mut slot_y: Vec<(Slot, f32, f32)> = Vec::new();
    for (i, slot) in slots.iter().enumerate() {
        let h = match slot {
            Slot::Add => add_h,
            _ => mt.chip_h,
        };
        slot_y.push((*slot, y, h));
        y += h + mt.drop;
        if i + 1 < slots.len() {
            y += mt.gap;
        }
    }
    let body_h = (y - m + mt.pad).ceil();
    let body = RectF::new(m, m, body_w, body_h);
    let col_x = |j: usize| left + j as f32 * (chip_w + mt.gap);

    let mut cells = Vec::new();
    let mut expand = None;
    let mut add = None;
    let mut add_note = None;
    let mut primary_row = RectF::new(body.x, m, body.w, mt.chip_h);
    let mut divider_y = None;
    let order: &[usize] = match n {
        0 => &[],
        1 => &[0],
        2 => &[0, 1],
        _ => &[1, 0, 2],
    };
    for (idx, (slot, sy, h)) in slot_y.iter().enumerate() {
        match slot {
            Slot::Primary => {
                for (j, &rank) in order.iter().enumerate() {
                    cells.push(Cell { rect: RectF::new(col_x(j), *sy, chip_w, *h), rank });
                }
                if has_more {
                    expand = Some(RectF::new(col_x(cols), *sy, expand_w, *h));
                }
                primary_row = RectF::new(body.x, *sy, body.w, *h);
                let neighbour = if primary_at_bottom { idx.checked_sub(1) } else { Some(idx + 1) };
                if let Some(nb) = neighbour.and_then(|i| slot_y.get(i)) {
                    divider_y = Some(if primary_at_bottom { sy - mt.gap / 2.0 - s } else { nb.1 - mt.gap / 2.0 - s });
                }
            }
            Slot::Extra(r) => {
                for j in 0..3 {
                    let rank = 3 + r * 3 + j;
                    if rank < n {
                        cells.push(Cell { rect: RectF::new(col_x(j), *sy, chip_w, *h), rank });
                    }
                }
            }
            Slot::Add => {
                add = Some(RectF::new(left, *sy, add_w, *h));
                if show_note || n == 0 {
                    add_note = Some(RectF::new(left + add_w + 4.0 * s, *sy, note_w, *h));
                }
            }
        }
    }

    BarLayout {
        width: (body_w + 2.0 * m).ceil() as u32,
        height: (body_h + 2.0 * m).ceil() as u32,
        body,
        cells,
        expand,
        add,
        add_label,
        add_note,
        expanded,
        primary_at_bottom,
        scale: s,
        primary_row,
        divider_y,
    }
}

pub fn render(theme: &Theme, fonts: &Fonts, l: &BarLayout, words: &[String], hover: Option<Hit>) -> Option<Pixmap> {
    let mut pm = Pixmap::new(l.width.max(1), l.height.max(1))?;
    if theme.is_forged() {
        render_forged(&mut pm, theme, fonts, l, words, hover);
    } else if theme.is_pixel() {
        render_pixel(&mut pm, theme, fonts, l, words, hover);
    } else {
        render_smooth(&mut pm, theme, fonts, l, words, hover);
    }
    Some(pm)
}

fn render_pixel(pm: &mut Pixmap, theme: &Theme, fonts: &Fonts, l: &BarLayout, words: &[String], hover: Option<Hit>) {
    let s = l.scale;
    let d = s * theme.bar.detail.clamp(0.3, 3.0);
    let b = &theme.bar;
    let c = &theme.chip;
    let mt = metrics(theme, fonts, s);
    let body = l.body;

    pixel::notched_outline(pm, body, mt.outline, b.outline);
    pixel::fill(pm, body, b.background);
    let inner = RectF::new(body.x + mt.cap, body.y + mt.band, body.w - 2.0 * mt.cap, body.h - mt.band);
    pixel::texture(pm, inner, &b.texture, b.texture_color, d);
    pixel::dots(pm, inner, b.dots, d);
    if mt.cap > 0.0 {
        let shade = (3.0 * d).round();
        pixel::rect(pm, body.x, body.y, mt.cap, body.h, b.end_caps);
        pixel::rect(pm, body.x + mt.cap - shade, body.y, shade, body.h, b.end_cap_shade);
        pixel::rect(pm, body.x + body.w - mt.cap, body.y, mt.cap, body.h, b.end_caps);
        pixel::rect(pm, body.x + body.w - mt.cap, body.y, shade, body.h, b.end_cap_shade);
    }
    let stripe_h = (b.stripe_height * s).round();
    if stripe_h > 0.0 {
        pixel::stripe(pm, RectF::new(body.x, body.y, body.w, stripe_h), &b.stripe, b.stripe_color, b.stripe_color2, d);
        pixel::pennants(pm, body.x, body.y + stripe_h, body.w, b.pennants, b.pennant_tips, d);
    }
    if b.snow_cap {
        pixel::snow_cap(pm, body, Rgba(255, 255, 255, 255), d);
    }
    if let Some(y) = l.divider_y {
        pixel::dashed_hline(pm, body.x + mt.cap + mt.pad, y, body.w - 2.0 * (mt.cap + mt.pad), b.row_divider, d);
    }

    let px = theme.font.size * s;
    let hf = hint_font(theme, fonts);
    let hint_px = c.hint_size * s;
    for cell in &l.cells {
        let r = cell.rect;
        let best = cell.rank == 0;
        let (bg, drop) = if best { (c.best_background, c.best_drop_color) } else { (c.background, c.drop_color) };
        let pressed_look = hover == Some(Hit::Word(cell.rank));
        let rr = if pressed_look { RectF::new(r.x, r.y + mt.drop.min(s.round()), r.w, r.h) } else { r };
        pixel::chip(pm, rr, bg, if pressed_look { mt.drop - s.round().min(mt.drop) } else { mt.drop }, drop);
        if pressed_look {
            pixel::fill(pm, rr, c.hover_background);
        }
        let Some(word) = words.get(cell.rank) else { continue };
        let font = if best && c.best_bold { &fonts.bold } else { &fonts.regular };
        let color = if best { c.best_text } else { c.text };
        let text_box = RectF::new(rr.x + mt.hint_left, rr.y, rr.w - mt.hint_left - mt.side, rr.h);
        let text = draw::ellipsize(font, px, word, text_box.w);
        draw::draw_text_centered(pm, font, px, &text, text_box, color);
        if c.show_hints && cell.rank < 9 {
            let hint = (cell.rank + 1).to_string();
            let base = draw::centered_baseline(hf, hint_px, rr.y + (4.0 * d).round() + hint_px / 2.0);
            let hc = if best { c.best_hint_text } else { c.hint_text };
            draw::draw_text(pm, hf, hint_px, &hint, rr.x + (5.0 * d).round(), base, hc);
        }
    }

    if let Some(e) = l.expand {
        let hov = hover == Some(Hit::Expand);
        let er = if hov { RectF::new(e.x, e.y + s.round().min(mt.drop), e.w, e.h) } else { e };
        pixel::chip(pm, er, c.expand_background, if hov { mt.drop - s.round().min(mt.drop) } else { mt.drop }, c.expand_drop_color);
        let up = l.primary_at_bottom != l.expanded;
        pixel::arrow(pm, er.cx(), er.cy(), up, c.arrow, d);
    }

    if let (Some(a), Some(label)) = (l.add, &l.add_label) {
        let add_px = px * 0.85;
        if hover == Some(Hit::Add) {
            pixel::fill(pm, a, c.add_outline.with_alpha_scaled(0.3));
        }
        pixel::inset_frame(pm, a, (2.0 * d).round().max(1.0), c.add_outline);
        draw::draw_text_centered(pm, &fonts.regular, add_px, label, a, c.add_text);
        if let Some(nr) = l.add_note {
            let base = draw::centered_baseline(&fonts.regular, add_px * 0.9, nr.cy());
            draw::draw_text(pm, &fonts.regular, add_px * 0.9, NOTE, nr.x + 6.0 * s, base, c.note_text);
        }
    }
}

fn render_forged(pm: &mut Pixmap, theme: &Theme, fonts: &Fonts, l: &BarLayout, words: &[String], hover: Option<Hit>) {
    let s = l.scale;
    let d = s * theme.bar.detail.clamp(0.3, 3.0);
    let b = &theme.bar;
    let c = &theme.chip;
    let mt = metrics(theme, fonts, s);
    let body = l.body;
    let radius = b.radius * s;
    let cr = c.radius * s;

    if b.shadow {
        draw::shadow(pm, body, radius, b.shadow_size * s, b.shadow_color);
    }
    let o = mt.outline;
    draw::fill_rrect(pm, RectF::new(body.x - o, body.y - o, body.w + 2.0 * o, body.h + 2.0 * o), radius + o, b.outline);
    forged::fill_rrect_v(pm, body, radius, b.background, b.background2, None);
    let mask = forged::rrect_mask(pm, body, radius);
    if mt.cap > 0.0 {
        forged::leather(pm, RectF::new(body.x, body.y, mt.cap, body.h), b.end_caps, b.end_cap_stripe, b.end_cap_shade, d, true, mask.as_ref());
        forged::leather(pm, RectF::new(body.x + body.w - mt.cap, body.y, mt.cap, body.h), b.end_caps, b.end_cap_stripe, b.end_cap_shade, d, false, mask.as_ref());
    }
    if mt.band > 0.0 {
        let band = RectF::new(body.x + mt.cap, body.y, body.w - 2.0 * mt.cap, mt.band);
        let st = forged::RuneStyle {
            text: &b.rune_text,
            px: b.rune_size * s,
            color: b.rune_color,
            glow: b.rune_glow,
            accent: b.rune_accent,
            accent_glow: b.rune_accent_glow,
            accent_scale: b.rune_accent_scale,
            once: b.rune_layout == "once",
        };
        forged::rune_band(pm, band, b.stripe_color, b.stripe_color2, b.band_line, &fonts.runes, &st, s, mask.as_ref());
    }
    forged::icicles(pm, body, b.icicles, s);
    if let Some(y) = l.divider_y {
        let x0 = body.x + mt.cap + mt.pad;
        forged::rect_in(pm, x0, (y + s).round(), body.w - 2.0 * (mt.cap + mt.pad), s.max(1.0).round(), b.row_divider, None);
    }

    let px = theme.font.size * s;
    let hint_px = c.hint_size * s;
    let inset = (c.drop * s).round();
    for cell in &l.cells {
        let r = cell.rect;
        let best = cell.rank == 0;
        let (bg, ins, glow) = if best { (c.best_background, c.best_drop_color, c.best_glow) } else { (c.background, c.drop_color, Rgba(0, 0, 0, 0)) };
        forged::chip(pm, r, cr, bg, ins, inset, c.soft_shadow, glow, s);
        if hover == Some(Hit::Word(cell.rank)) {
            draw::fill_rrect(pm, r, cr, c.hover_background);
        }
        let Some(word) = words.get(cell.rank) else { continue };
        let font = if best && c.best_bold { &fonts.bold } else { &fonts.regular };
        let color = if best { c.best_text } else { c.text };
        let text_box = RectF::new(r.x + mt.hint_left, r.y - inset / 2.0, r.w - mt.hint_left - mt.side, r.h);
        let text = draw::ellipsize(font, px, word, text_box.w);
        draw::draw_text_centered(pm, font, px, &text, text_box, color);
        if c.show_hints && cell.rank < 9 {
            let hint = (cell.rank + 1).to_string();
            let base = draw::centered_baseline(&fonts.hint, hint_px, r.y + (3.0 * d).round() + hint_px / 2.0);
            let hc = if best { c.best_hint_text } else { c.hint_text };
            draw::draw_text(pm, &fonts.hint, hint_px, &hint, r.x + (5.0 * d).round(), base, hc);
        }
    }

    if let Some(e) = l.expand {
        forged::chip(pm, e, cr, c.expand_background, c.expand_drop_color, inset, c.soft_shadow, c.expand_glow, s);
        if hover == Some(Hit::Expand) {
            draw::fill_rrect(pm, e, cr, c.hover_background);
        }
        let up = l.primary_at_bottom != l.expanded;
        let (cx, cy, w, h) = (e.cx(), e.cy() - inset / 2.0, 4.0 * s, 2.2 * s);
        let pts = if up { [(cx - w, cy + h), (cx, cy - h), (cx + w, cy + h)] } else { [(cx - w, cy - h), (cx, cy + h), (cx + w, cy - h)] };
        draw::line(pm, &pts, c.arrow, 1.7 * s);
    }

    if let (Some(a), Some(label)) = (l.add, &l.add_label) {
        let add_px = px * 0.85;
        if hover == Some(Hit::Add) {
            draw::fill_rrect(pm, a, cr, c.add_outline.with_alpha_scaled(0.25));
        }
        let bw = (1.5 * s).max(1.0);
        draw::stroke_rrect(pm, a.inset(bw / 2.0), cr, c.add_outline, bw);
        draw::draw_text_centered(pm, &fonts.regular, add_px, label, a, c.add_text);
        if let Some(nr) = l.add_note {
            let base = draw::centered_baseline(&fonts.regular, add_px * 0.9, nr.cy());
            draw::draw_text(pm, &fonts.regular, add_px * 0.9, NOTE, nr.x + 6.0 * s, base, c.note_text);
        }
    }
}

fn render_smooth(pm: &mut Pixmap, theme: &Theme, fonts: &Fonts, l: &BarLayout, words: &[String], hover: Option<Hit>) {
    let s = l.scale;
    let c = &theme.chip;
    let b = &theme.bar;
    let radius = b.radius * s;
    let mt = metrics(theme, fonts, s);

    if b.shadow {
        draw::shadow(pm, l.body, radius, b.shadow_size * s, b.shadow_color);
    }
    draw::fill_rrect(pm, l.body, radius, b.background);
    let bw = b.border_width * s;
    draw::stroke_rrect(pm, l.body.inset(bw / 2.0), radius - bw / 2.0, b.border, bw);
    if let Some(y) = l.divider_y {
        draw::line(pm, &[(l.body.x + radius, y + s), (l.body.x + l.body.w - radius, y + s)], b.row_divider, s.max(1.0));
    }

    let px = theme.font.size * s;
    let hint_px = c.hint_size * s;
    for (i, cell) in l.cells.iter().enumerate() {
        let r = cell.rect;
        if c.background.3 > 0 || c.best_background.3 > 0 {
            let bg = if cell.rank == 0 { c.best_background } else { c.background };
            draw::fill_rrect(pm, r, c.radius * s, bg);
        }
        if hover == Some(Hit::Word(cell.rank)) {
            draw::fill_rrect(pm, r, c.radius * s, c.hover_background);
        }
        let next_in_row = l
            .cells
            .get(i + 1)
            .filter(|n| n.rect.y == r.y)
            .map(|n| Hit::Word(n.rank))
            .or_else(|| l.expand.filter(|e| e.y == r.y && e.x > r.x).map(|_| Hit::Expand));
        if let Some(next) = next_in_row {
            if hover != Some(Hit::Word(cell.rank)) && hover != Some(next) {
                let x = r.x + r.w + c.gap * s / 2.0;
                draw::line(pm, &[(x, r.y + r.h * 0.28), (x, r.y + r.h * 0.72)], c.divider, s.max(1.0));
            }
        }

        let Some(word) = words.get(cell.rank) else { continue };
        let best = cell.rank == 0;
        let font = if best && c.best_bold { &fonts.bold } else { &fonts.regular };
        let color = if best { c.best_text } else { c.text };
        let text = draw::ellipsize(font, px, word, r.w - 2.0 * mt.side);
        draw::draw_text_centered(pm, font, px, &text, r, color);

        if c.show_hints && cell.rank < 9 {
            let hint = (cell.rank + 1).to_string();
            let hf = hint_font(theme, fonts);
            let base = draw::centered_baseline(hf, hint_px, r.cy());
            draw::draw_text(pm, hf, hint_px, &hint, r.x + 7.0 * s, base, c.hint_text);
        }
    }

    if let Some(e) = l.expand {
        if hover == Some(Hit::Expand) {
            draw::fill_rrect(pm, e, c.radius * s, c.hover_background);
        }
        let up = l.primary_at_bottom != l.expanded;
        let (cx, cy, w, h) = (e.cx(), e.cy(), 5.0 * s, 2.6 * s);
        let pts = if up { [(cx - w, cy + h), (cx, cy - h), (cx + w, cy + h)] } else { [(cx - w, cy - h), (cx, cy + h), (cx + w, cy - h)] };
        draw::line(pm, &pts, c.arrow, 1.8 * s);
    }

    if let (Some(a), Some(label)) = (l.add, &l.add_label) {
        let add_px = px * 0.85;
        if hover == Some(Hit::Add) {
            draw::fill_rrect(pm, a, a.h / 2.0, c.hover_background);
        }
        draw::stroke_rrect(pm, a.inset(0.75 * s), a.h / 2.0, c.add_outline, 1.5 * s);
        draw::draw_text_centered(pm, &fonts.regular, add_px, label, a, c.add_text);
        if let Some(nr) = l.add_note {
            let base = draw::centered_baseline(&fonts.regular, add_px * 0.9, nr.cy());
            draw::draw_text(pm, &fonts.regular, add_px * 0.9, NOTE, nr.x + 6.0 * s, base, c.note_text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fonts() -> Fonts {
        Fonts::load(&crate::theme::FontSpec { regular: "builtin:pixelify".into(), bold: "builtin:pixelify-bold".into(), size: 19.0 }, &[]).unwrap()
    }

    #[test]
    fn layouts_for_every_shape() {
        let f = fonts();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let words: Vec<String> = (0..9).map(|i| format!("word{i}")).collect();
        for name in ["christmas", "arcade", "dark", "light", "fimbulwinter"] {
            let t = Theme::from_toml(&std::fs::read_to_string(dir.join(format!("{name}.toml"))).unwrap()).unwrap();
            for n in [0, 1, 2, 3, 5, 9] {
                for add in [None, Some("Yggdrasil")] {
                    if n == 0 && add.is_none() {
                        continue;
                    }
                    for (exp, bottom) in [(false, true), (true, true), (true, false)] {
                        let l = layout(&t, &f, 1.25, &words[..n], exp, bottom, add);
                        assert_eq!(l.cells.len(), if exp { n } else { n.min(3) });
                        assert_eq!(l.add.is_some(), add.is_some());
                        for c in &l.cells {
                            assert!(c.rect.x >= l.body.x && c.rect.x + c.rect.w <= l.body.x + l.body.w + 0.5, "{name} {n}");
                            assert!(c.rect.y >= l.body.y && c.rect.y + c.rect.h <= l.body.y + l.body.h + 0.5, "{name} {n}");
                        }
                        if let Some(a) = l.add {
                            assert_eq!(l.hit(a.cx(), a.cy()), Some(Hit::Add));
                        }
                        assert!(render(&t, &f, &l, &words[..n], None).is_some());
                    }
                }
            }
        }
    }
}
