//! Drawing primitives on top of tiny-skia, plus text via ab_glyph.

use ab_glyph::{point, Font, FontArc, PxScale, ScaleFont};
use tiny_skia::{FillRule, LineCap, Paint, Path, PathBuilder, Pixmap, PremultipliedColorU8, Stroke, Transform};

use crate::theme::Rgba;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> RectF {
        RectF { x, y, w, h }
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
    pub fn inset(&self, d: f32) -> RectF {
        RectF::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
}

pub fn rounded_rect(r: RectF, radius: f32) -> Option<Path> {
    let rad = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    let k = 0.552_284_8 * rad;
    let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
    let mut pb = PathBuilder::new();
    pb.move_to(x0 + rad, y0);
    pb.line_to(x1 - rad, y0);
    pb.cubic_to(x1 - rad + k, y0, x1, y0 + rad - k, x1, y0 + rad);
    pb.line_to(x1, y1 - rad);
    pb.cubic_to(x1, y1 - rad + k, x1 - rad + k, y1, x1 - rad, y1);
    pb.line_to(x0 + rad, y1);
    pb.cubic_to(x0 + rad - k, y1, x0, y1 - rad + k, x0, y1 - rad);
    pb.line_to(x0, y0 + rad);
    pb.cubic_to(x0, y0 + rad - k, x0 + rad - k, y0, x0 + rad, y0);
    pb.close();
    pb.finish()
}

fn paint(c: Rgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c.sk());
    p.anti_alias = true;
    p
}

pub fn fill_path(pm: &mut Pixmap, path: &Path, c: Rgba) {
    if c.3 == 0 {
        return;
    }
    pm.fill_path(path, &paint(c), FillRule::Winding, Transform::identity(), None);
}

pub fn stroke_path(pm: &mut Pixmap, path: &Path, c: Rgba, width: f32) {
    if c.3 == 0 || width <= 0.0 {
        return;
    }
    let stroke = Stroke { width, line_cap: LineCap::Round, ..Stroke::default() };
    pm.stroke_path(path, &paint(c), &stroke, Transform::identity(), None);
}

pub fn fill_rrect(pm: &mut Pixmap, r: RectF, radius: f32, c: Rgba) {
    if let Some(p) = rounded_rect(r, radius) {
        fill_path(pm, &p, c);
    }
}

pub fn stroke_rrect(pm: &mut Pixmap, r: RectF, radius: f32, c: Rgba, width: f32) {
    if let Some(p) = rounded_rect(r, radius) {
        stroke_path(pm, &p, c, width);
    }
}

pub fn circle(cx: f32, cy: f32, r: f32) -> Option<Path> {
    PathBuilder::from_circle(cx, cy, r)
}

pub fn line(pm: &mut Pixmap, pts: &[(f32, f32)], c: Rgba, width: f32) {
    let mut pb = PathBuilder::new();
    for (i, &(x, y)) in pts.iter().enumerate() {
        if i == 0 {
            pb.move_to(x, y)
        } else {
            pb.line_to(x, y)
        }
    }
    if let Some(p) = pb.finish() {
        stroke_path(pm, &p, c, width);
    }
}

/// Soft drop shadow made of stacked translucent rounded rects.
pub fn shadow(pm: &mut Pixmap, body: RectF, radius: f32, size: f32, c: Rgba) {
    if size <= 0.0 || c.3 == 0 {
        return;
    }
    let steps = 8;
    for i in 0..steps {
        let t = (i + 1) as f32 / steps as f32;
        let spread = size * t;
        let r = RectF::new(body.x - spread * 0.6, body.y - spread * 0.4, body.w + spread * 1.2, body.h + spread * 1.2);
        let a = (1.0 - t).powi(2) * 0.35;
        fill_rrect(pm, r, radius + spread, c.with_alpha_scaled(a));
    }
}

// ---------------------------------------------------------------- text

/// `px` is the font size in pixels (em size), like CSS font-size.
pub fn scale_for(font: &FontArc, px: f32) -> PxScale {
    let upem = font.units_per_em().unwrap_or(1000.0);
    PxScale::from(px * font.height_unscaled() / upem)
}

pub fn measure(font: &FontArc, px: f32, text: &str) -> f32 {
    let sf = font.as_scaled(scale_for(font, px));
    let mut w = 0.0;
    let mut prev = None;
    for ch in text.chars() {
        let g = sf.glyph_id(ch);
        if let Some(p) = prev {
            w += sf.kern(p, g);
        }
        w += sf.h_advance(g);
        prev = Some(g);
    }
    w
}

/// Shortens `text` with an ellipsis until it fits in `max_w`.
pub fn ellipsize(font: &FontArc, px: f32, text: &str, max_w: f32) -> String {
    if measure(font, px, text) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    for keep in (1..chars.len()).rev() {
        let s: String = chars[..keep].iter().collect::<String>() + "…";
        if measure(font, px, &s) <= max_w {
            return s;
        }
    }
    "…".to_string()
}

/// Baseline that vertically centres the font's ascent/descent box on `cy`.
pub fn centered_baseline(font: &FontArc, px: f32, cy: f32) -> f32 {
    let sf = font.as_scaled(scale_for(font, px));
    cy + (sf.ascent() + sf.descent()) / 2.0
}

pub fn draw_text(pm: &mut Pixmap, font: &FontArc, px: f32, text: &str, x: f32, baseline: f32, c: Rgba) {
    let scale = scale_for(font, px);
    let sf = font.as_scaled(scale);
    let mut caret = x;
    let mut prev = None;
    for ch in text.chars() {
        let id = sf.glyph_id(ch);
        if let Some(p) = prev {
            caret += sf.kern(p, id);
        }
        let glyph = id.with_scale_and_position(scale, point(caret.round(), baseline.round()));
        caret += sf.h_advance(id);
        prev = Some(id);
        if let Some(og) = font.outline_glyph(glyph) {
            let b = og.px_bounds();
            og.draw(|gx, gy, cov| {
                blend(pm, b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32, c, cov);
            });
        }
    }
}

/// Text centred in `r`.
pub fn draw_text_centered(pm: &mut Pixmap, font: &FontArc, px: f32, text: &str, r: RectF, c: Rgba) {
    let w = measure(font, px, text);
    let baseline = centered_baseline(font, px, r.cy());
    draw_text(pm, font, px, text, r.cx() - w / 2.0, baseline, c);
}

pub(crate) fn blend(pm: &mut Pixmap, x: i32, y: i32, c: Rgba, coverage: f32) {
    if x < 0 || y < 0 || x >= pm.width() as i32 || y >= pm.height() as i32 {
        return;
    }
    // Slight boost so small text on dark backgrounds doesn't look thin.
    let cov = coverage.clamp(0.0, 1.0).powf(0.85);
    let a = c.3 as f32 / 255.0 * cov;
    if a <= 0.0 {
        return;
    }
    let idx = (y as u32 * pm.width() + x as u32) as usize;
    let px = &mut pm.pixels_mut()[idx];
    let inv = 1.0 - a;
    let r = c.0 as f32 * a + px.red() as f32 * inv;
    let g = c.1 as f32 * a + px.green() as f32 * inv;
    let b = c.2 as f32 * a + px.blue() as f32 * inv;
    let al = 255.0 * a + px.alpha() as f32 * inv;
    let al8 = al.round().clamp(0.0, 255.0) as u8;
    let ch = |v: f32| (v.round().clamp(0.0, 255.0) as u8).min(al8);
    if let Some(p) = PremultipliedColorU8::from_rgba(ch(r), ch(g), ch(b), al8) {
        *px = p;
    }
}

/// Premultiplied BGRA bytes, the layout Windows layered windows expect.
pub fn to_bgra(pm: &Pixmap) -> Vec<u8> {
    let mut out = pm.data().to_vec();
    for px in out.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    out
}
