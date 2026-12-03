//! The suggestion bar: 3 suggestions, expandable to 9 (3×3).
//!
//! Collapsed, the best suggestion sits in the middle: [2] [1] [3].
//! Expanded, extra rows grow away from the text you are typing, so the
//! first row always stays next to your cursor.

use tiny_skia::Pixmap;

use crate::draw::{self, RectF};
use crate::fonts::Fonts;
use crate::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// Suggestion by rank (0 = best).
    Word(usize),
    Expand,
}

#[derive(Debug, Clone)]
pub struct Cell {
    pub rect: RectF,
    pub rank: usize,
}

#[derive(Debug, Clone)]
pub struct BarLayout {
    /// Full window size, including the shadow margin.
    pub width: u32,
    pub height: u32,
    /// The visible bar inside the window.
    pub body: RectF,
    pub cells: Vec<Cell>,
    pub expand: Option<RectF>,
    pub expanded: bool,
    pub primary_at_bottom: bool,
    pub scale: f32,
    /// Vertical centre of the first row, relative to the window.
    pub primary_row: RectF,
}

impl BarLayout {
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        if let Some(e) = self.expand {
            if e.contains(x, y) {
                return Some(Hit::Expand);
            }
        }
        self.cells.iter().find(|c| c.rect.contains(x, y)).map(|c| Hit::Word(c.rank))
    }

    /// How many suggestions are on screen (Alt+n only picks visible ones).
    pub fn visible_count(&self) -> usize {
        self.cells.len()
    }
}

fn margin(theme: &Theme, s: f32) -> f32 {
    (if theme.bar.shadow { theme.bar.shadow_size * 1.3 } else { 0.0 } * s + 1.0).ceil()
}

pub fn layout(theme: &Theme, fonts: &Fonts, scale: f32, words: &[String], expanded: bool, primary_at_bottom: bool) -> BarLayout {
    let s = scale;
    let c = &theme.chip;
    let pad = theme.bar.padding * s;
    let chip_h = (c.height * s).round();
    let gap = c.gap * s;
    let m = margin(theme, s);
    let n = words.len().min(9);
    let has_more = n > 3;
    let expanded = expanded && has_more;
    let cols = n.clamp(1, 3);

    // Equal-width chips sized to the widest of all nine words, so expanding
    // never changes the bar's width.
    let px = theme.font.size * s;
    let hint_room = if c.show_hints { draw::measure(&fonts.regular, c.hint_size * s, "9") + 10.0 * s } else { 0.0 };
    let side = (c.text_padding * s).max(hint_room);
    let widest = words[..n]
        .iter()
        .enumerate()
        .map(|(rank, w)| {
            let f = if rank == 0 && c.best_bold { &fonts.bold } else { &fonts.regular };
            draw::measure(f, px, w)
        })
        .fold(0.0_f32, f32::max);
    let chip_w = (widest + 2.0 * side).clamp(c.min_width * s, c.max_width.max(c.min_width) * s).ceil();
    let expand_w = if has_more { chip_h } else { 0.0 };

    let rows = if expanded { 1 + (n - 3).div_ceil(3) } else { 1 };
    let row_w = cols as f32 * chip_w + (cols as f32 - 1.0) * gap + if has_more { gap + expand_w } else { 0.0 };
    let body_w = (row_w + 2.0 * pad).ceil();
    let body_h = (rows as f32 * chip_h + (rows as f32 - 1.0) * gap + 2.0 * pad).ceil();
    let body = RectF::new(m, m, body_w, body_h);
    let row_y = |i: usize| m + pad + i as f32 * (chip_h + gap);
    let col_x = |j: usize| m + pad + j as f32 * (chip_w + gap);

    let primary_idx = if primary_at_bottom { rows - 1 } else { 0 };
    let order: &[usize] = match n {
        0 => &[],
        1 => &[0],
        2 => &[0, 1],
        _ => &[1, 0, 2],
    };
    let mut cells: Vec<Cell> =
        order.iter().enumerate().map(|(j, &rank)| Cell { rect: RectF::new(col_x(j), row_y(primary_idx), chip_w, chip_h), rank }).collect();
    if expanded {
        for rank in 3..n {
            let r = (rank - 3) / 3;
            let j = (rank - 3) % 3;
            let row = if primary_at_bottom { rows - 2 - r } else { 1 + r };
            cells.push(Cell { rect: RectF::new(col_x(j), row_y(row), chip_w, chip_h), rank });
        }
    }
    let expand = has_more.then(|| RectF::new(col_x(cols), row_y(primary_idx), expand_w, chip_h));

    BarLayout {
        width: (body_w + 2.0 * m).ceil() as u32,
        height: (body_h + 2.0 * m).ceil() as u32,
        body,
        cells,
        expand,
        expanded,
        primary_at_bottom,
        scale: s,
        primary_row: RectF::new(body.x, row_y(primary_idx), body.w, chip_h),
    }
}

pub fn render(theme: &Theme, fonts: &Fonts, l: &BarLayout, words: &[String], hover: Option<Hit>) -> Option<Pixmap> {
    let s = l.scale;
    let c = &theme.chip;
    let b = &theme.bar;
    let mut pm = Pixmap::new(l.width.max(1), l.height.max(1))?;
    let radius = b.radius * s;

    if b.shadow {
        draw::shadow(&mut pm, l.body, radius, b.shadow_size * s, b.shadow_color);
    }
    draw::fill_rrect(&mut pm, l.body, radius, b.background);
    let bw = b.border_width * s;
    draw::stroke_rrect(&mut pm, l.body.inset(bw / 2.0), radius - bw / 2.0, b.border, bw);

    let px = theme.font.size * s;
    let hint_px = c.hint_size * s;
    let side = c.text_padding * s;
    for (i, cell) in l.cells.iter().enumerate() {
        let r = cell.rect;
        if hover == Some(Hit::Word(cell.rank)) {
            draw::fill_rrect(&mut pm, r, c.radius * s, c.hover_background);
        }
        // Divider to the right, unless the next thing in this row is hovered.
        let next_in_row = l
            .cells
            .get(i + 1)
            .filter(|n| n.rect.y == r.y)
            .map(|n| Hit::Word(n.rank))
            .or_else(|| l.expand.filter(|e| e.y == r.y && e.x > r.x).map(|_| Hit::Expand));
        if let Some(next) = next_in_row {
            if hover != Some(Hit::Word(cell.rank)) && hover != Some(next) {
                let x = r.x + r.w + c.gap * s / 2.0;
                draw::line(&mut pm, &[(x, r.y + r.h * 0.28), (x, r.y + r.h * 0.72)], c.divider, s.max(1.0));
            }
        }

        let Some(word) = words.get(cell.rank) else { continue };
        let best = cell.rank == 0;
        let font = if best && c.best_bold { &fonts.bold } else { &fonts.regular };
        let color = if best { c.best_text } else { c.text };
        let text = draw::ellipsize(font, px, word, r.w - 2.0 * side);
        draw::draw_text_centered(&mut pm, font, px, &text, r, color);

        if c.show_hints && cell.rank < 9 {
            let hint = (cell.rank + 1).to_string();
            let base = draw::centered_baseline(&fonts.regular, hint_px, r.cy());
            draw::draw_text(&mut pm, &fonts.regular, hint_px, &hint, r.x + 7.0 * s, base, c.hint_text);
        }
    }

    if let Some(e) = l.expand {
        if hover == Some(Hit::Expand) {
            draw::fill_rrect(&mut pm, e, c.radius * s, c.hover_background);
        }
        // Arrow points where the bar will grow (or shrink back).
        let grows_up = l.primary_at_bottom;
        let up = grows_up != l.expanded;
        let (cx, cy, w, h) = (e.cx(), e.cy(), 5.0 * s, 2.6 * s);
        let pts = if up { [(cx - w, cy + h), (cx, cy - h), (cx + w, cy + h)] } else { [(cx - w, cy - h), (cx, cy + h), (cx + w, cy - h)] };
        draw::line(&mut pm, &pts, c.text, 1.8 * s);
    }
    Some(pm)
}
