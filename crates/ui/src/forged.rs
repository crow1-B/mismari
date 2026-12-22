//! Drawing for the "forged" style: smooth carved stone, iron, leather and
//! glowing runes.

use ab_glyph::FontArc;
use tiny_skia::{FillRule, GradientStop, LinearGradient, Mask, Paint, PathBuilder, Pixmap, Point, Rect, SpreadMode, Transform};

use crate::draw::{self, RectF};
use crate::theme::Rgba;

fn paint_solid(c: Rgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c.sk());
    p.anti_alias = true;
    p
}

/// Rounded rectangle filled with a vertical gradient from `top` to `bottom`.
pub fn fill_rrect_v(pm: &mut Pixmap, r: RectF, radius: f32, top: Rgba, bottom: Rgba, mask: Option<&Mask>) {
    let Some(path) = draw::rounded_rect(r, radius) else { return };
    let bottom = if bottom.3 == 0 { top } else { bottom };
    let shader = LinearGradient::new(
        Point::from_xy(0.0, r.y),
        Point::from_xy(0.0, r.y + r.h),
        vec![GradientStop::new(0.0, top.sk()), GradientStop::new(1.0, bottom.sk())],
        SpreadMode::Pad,
        Transform::identity(),
    );
    let mut p = Paint { anti_alias: true, ..Paint::default() };
    match shader {
        Some(s) => p.shader = s,
        None => p.set_color(top.sk()),
    }
    pm.fill_path(&path, &p, FillRule::Winding, Transform::identity(), mask);
}

/// Soft coloured light around `r`, spreading `size` pixels out.
pub fn glow(pm: &mut Pixmap, r: RectF, radius: f32, c: Rgba, size: f32) {
    if c.3 == 0 || size <= 0.0 {
        return;
    }
    let steps = 7;
    for i in (0..steps).rev() {
        let t = (i + 1) as f32 / steps as f32;
        let spread = size * t;
        let a = (1.0 - t).powf(1.6) * 0.5;
        draw::fill_rrect(pm, RectF::new(r.x - spread, r.y - spread, r.w + 2.0 * spread, r.h + 2.0 * spread), radius + spread, c.with_alpha_scaled(a));
    }
}

/// A mask that is opaque inside the rounded rectangle `r`.
pub fn rrect_mask(pm: &Pixmap, r: RectF, radius: f32) -> Option<Mask> {
    let mut m = Mask::new(pm.width(), pm.height())?;
    let path = draw::rounded_rect(r, radius)?;
    m.fill_path(&path, FillRule::Winding, true, Transform::identity());
    Some(m)
}

pub fn rect_in(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, c: Rgba, mask: Option<&Mask>) {
    if c.3 == 0 || w <= 0.0 || h <= 0.0 {
        return;
    }
    if let Some(rr) = Rect::from_xywh(x, y, w, h) {
        pm.fill_rect(rr, &paint_solid(c), Transform::identity(), mask);
    }
}

/// Leather wrapped around a bar end: diagonal bands, with a darker edge on
/// the side that meets the bar.
#[allow(clippy::too_many_arguments)]
pub fn leather(pm: &mut Pixmap, r: RectF, base: Rgba, stripe: Rgba, shade: Rgba, s: f32, shade_right: bool, mask: Option<&Mask>) {
    let (w, h) = (r.w.round().max(1.0), r.h.round().max(1.0));
    let Some(mut sub) = Pixmap::new(w as u32, h as u32) else { return };
    sub.fill(base.sk());
    if stripe.3 > 0 {
        let step = 7.0 * s;
        let band = 2.0 * s;
        let mut off = -h;
        while off < w + h {
            let mut pb = PathBuilder::new();
            pb.move_to(off, h);
            pb.line_to(off + band, h);
            pb.line_to(off + band + h * 0.7, 0.0);
            pb.line_to(off + h * 0.7, 0.0);
            pb.close();
            if let Some(path) = pb.finish() {
                sub.fill_path(&path, &paint_solid(stripe), FillRule::Winding, Transform::identity(), None);
            }
            off += step;
        }
    }
    let sw = (2.0 * s).max(1.0);
    let x = if shade_right { w - sw } else { 0.0 };
    rect_in(&mut sub, x, 0.0, sw, h, shade, None);
    pm.draw_pixmap(r.x.round() as i32, r.y.round() as i32, sub.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), mask);
}

/// Thin icicles hanging under `body`.
pub fn icicles(pm: &mut Pixmap, body: RectF, c: Rgba, d: f32) {
    if c.3 == 0 {
        return;
    }
    const SPIKES: &[(f32, f32, f32)] = &[(8.0, 6.0, 7.0), (40.0, 4.0, 4.0), (70.0, 8.0, 9.0), (118.0, 4.0, 5.0), (150.0, 6.0, 8.0), (196.0, 4.0, 4.0), (228.0, 6.0, 7.0), (270.0, 4.0, 5.0)];
    let x0 = body.x + 20.0 * d;
    let span = body.w - 40.0 * d;
    if span <= 0.0 {
        return;
    }
    let y = body.y + body.h;
    for (sx, w, h) in SPIKES {
        let cx = x0 + sx / 300.0 * span;
        let mut pb = PathBuilder::new();
        pb.move_to(cx, y - 0.5);
        pb.line_to(cx + w * d / 2.0, y + h * d);
        pb.line_to(cx + w * d, y - 0.5);
        pb.close();
        if let Some(p) = pb.finish() {
            draw::fill_path(pm, &p, c);
        }
    }
}

/// A rounded chip with a darker strip along its bottom edge (like a raised
/// tile), an optional soft shadow under it and an optional glow around it.
#[allow(clippy::too_many_arguments)]
pub fn chip(pm: &mut Pixmap, r: RectF, radius: f32, bg: Rgba, inset: Rgba, inset_h: f32, shadow: Rgba, glow_c: Rgba, s: f32) {
    glow(pm, r, radius, glow_c, 7.0 * s);
    if shadow.3 > 0 {
        draw::fill_rrect(pm, RectF::new(r.x, r.y + 1.5 * s, r.w, r.h + 0.5 * s), radius, shadow.with_alpha_scaled(0.5));
        draw::fill_rrect(pm, RectF::new(r.x - 0.5 * s, r.y + 2.0 * s, r.w + s, r.h + s), radius + s, shadow.with_alpha_scaled(0.25));
    }
    if inset_h > 0.0 && inset.3 > 0 {
        draw::fill_rrect(pm, r, radius, inset);
        if let Some(m) = rrect_mask(pm, r, radius) {
            let top = RectF::new(r.x, r.y, r.w, r.h - inset_h);
            let Some(path) = draw::rounded_rect(RectF::new(top.x, top.y, top.w, top.h + radius), radius) else { return };
            pm.fill_path(&path, &paint_solid(bg), FillRule::Winding, Transform::identity(), Some(&m));
        }
    } else {
        draw::fill_rrect(pm, r, radius, bg);
    }
}

/// How the runes in a band look. A letter written in braces in `text`,
/// like `{ᛊ}`, is the accent: drawn bigger, in its own colour and glow.
pub struct RuneStyle<'a> {
    pub text: &'a str,
    pub px: f32,
    pub color: Rgba,
    pub glow: Rgba,
    pub accent: Rgba,
    pub accent_glow: Rgba,
    pub accent_scale: f32,
    /// Show the text once, centred, instead of repeating it.
    pub once: bool,
}

fn parse_runes(text: &str) -> Vec<(char, bool)> {
    let mut out = Vec::new();
    let mut accent = false;
    for ch in text.chars() {
        match ch {
            '{' => accent = true,
            '}' => accent = false,
            c => out.push((c, accent)),
        }
    }
    out
}

/// Draws letter by letter with extra space between letters; accent letters
/// go on their own layer. Returns the width used.
#[allow(clippy::too_many_arguments)]
fn draw_spaced(
    layers: Option<(&mut Pixmap, &mut Pixmap)>,
    font: &FontArc,
    px: f32,
    accent_px: f32,
    text: &[(char, bool)],
    x: f32,
    baseline: f32,
    spacing: f32,
) -> f32 {
    let mut cx = x;
    let mut buf = [0u8; 4];
    let white = Rgba(255, 255, 255, 255);
    let mut layers = layers;
    for (ch, accent) in text {
        let s = ch.encode_utf8(&mut buf);
        let size = if *accent { accent_px } else { px };
        let w = draw::measure(font, size, s);
        if *ch != ' ' {
            if let Some((normal, acc)) = layers.as_mut() {
                let target: &mut Pixmap = if *accent { acc } else { normal };
                let base = if *accent { baseline + (accent_px - px) * 0.3 } else { baseline };
                draw::draw_text(target, font, size, s, cx, base, white);
            }
        }
        cx += w + spacing;
    }
    cx - x
}

/// A band filled with a top-to-bottom gradient, a line along its bottom
/// edge, and runes across it with a soft glow.
#[allow(clippy::too_many_arguments)]
pub fn rune_band(pm: &mut Pixmap, band: RectF, top: Rgba, bottom: Rgba, line: Rgba, font: &FontArc, st: &RuneStyle, s: f32, mask: Option<&Mask>) {
    let Some(rect) = Rect::from_xywh(band.x, band.y, band.w, band.h) else { return };
    let bottom = if bottom.3 == 0 { top } else { bottom };
    let mut p = Paint::default();
    if let Some(sh) = LinearGradient::new(
        Point::from_xy(0.0, band.y),
        Point::from_xy(0.0, band.y + band.h),
        vec![GradientStop::new(0.0, top.sk()), GradientStop::new(1.0, bottom.sk())],
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        p.shader = sh;
    } else {
        p.set_color(top.sk());
    }
    pm.fill_rect(rect, &p, Transform::identity(), mask);
    let lw = (1.0 * s).max(1.0).round();
    rect_in(pm, band.x, band.y + band.h - lw, band.w, lw, line, mask);
    let text = parse_runes(if st.once { st.text.trim() } else { st.text });
    if text.iter().all(|(c, _)| c.is_whitespace()) {
        return;
    }

    let w = band.w.ceil().max(1.0) as u32;
    let h = (band.h - lw).ceil().max(1.0) as u32;
    let (Some(mut normal), Some(mut acc)) = (Pixmap::new(w, h), Pixmap::new(w, h)) else { return };
    let scale = st.accent_scale.clamp(0.5, 3.0);
    if st.once {
        let room = w as f32 - 14.0 * s;
        let mut px = st.px;
        let mut adv = draw_spaced(None, font, px, px * scale, &text, 0.0, 0.0, px * 0.4) - px * 0.4;
        if adv > room && adv > 0.0 {
            px = (px * room / adv).max(px * 0.6);
            adv = draw_spaced(None, font, px, px * scale, &text, 0.0, 0.0, px * 0.4) - px * 0.4;
        }
        let base = draw::centered_baseline(font, px, h as f32 / 2.0);
        let x = ((w as f32 - adv) / 2.0).max(7.0 * s).round();
        draw_spaced(Some((&mut normal, &mut acc)), font, px, px * scale, &text, x, base, px * 0.4);
    } else {
        let px = st.px;
        let base = draw::centered_baseline(font, px, h as f32 / 2.0);
        let mut x = 7.0 * s;
        while x < w as f32 {
            let adv = draw_spaced(Some((&mut normal, &mut acc)), font, px, px * scale, &text, x, base, px * 0.4);
            if adv <= 0.0 {
                break;
            }
            x += adv;
        }
    }
    let rad = (3.0 * s).round().max(1.0) as i32;
    let blurred = |pm: &Pixmap| {
        let a: Vec<f32> = pm.pixels().iter().map(|p| p.alpha() as f32 / 255.0).collect();
        let mut g = a.clone();
        box_blur(&mut g, w as usize, h as usize, rad);
        box_blur(&mut g, w as usize, h as usize, rad);
        (a, g)
    };
    let (na, ng) = blurred(&normal);
    let (aa, ag) = blurred(&acc);
    let Some(mut out) = Pixmap::new(w, h) else { return };
    for y in 0..h as i32 {
        for xx in 0..w as i32 {
            let i = (y as u32 * w + xx as u32) as usize;
            let g = (ng[i] * 1.8).min(1.0);
            if g > 0.003 {
                draw::blend(&mut out, xx, y, st.glow, g);
            }
            let g = (ag[i] * 2.6).min(1.0);
            if g > 0.003 {
                draw::blend(&mut out, xx, y, st.accent_glow, g);
            }
            if na[i] > 0.0 {
                draw::blend(&mut out, xx, y, st.color, na[i]);
            }
            if aa[i] > 0.0 {
                draw::blend(&mut out, xx, y, st.accent, aa[i]);
            }
        }
    }
    pm.draw_pixmap(band.x.round() as i32, band.y.round() as i32, out.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), mask);
}

fn box_blur(a: &mut [f32], w: usize, h: usize, r: i32) {
    let mut tmp = vec![0.0f32; a.len()];
    let norm = 1.0 / (2 * r + 1) as f32;
    for y in 0..h {
        let row = &a[y * w..(y + 1) * w];
        let mut sum = 0.0;
        for k in -r..=r {
            sum += row[k.clamp(0, w as i32 - 1) as usize];
        }
        for x in 0..w {
            tmp[y * w + x] = sum * norm;
            let out_i = (x as i32 - r).clamp(0, w as i32 - 1) as usize;
            let in_i = (x as i32 + r + 1).clamp(0, w as i32 - 1) as usize;
            sum += row[in_i] - row[out_i];
        }
    }
    for x in 0..w {
        let mut sum = 0.0;
        for k in -r..=r {
            sum += tmp[k.clamp(0, h as i32 - 1) as usize * w + x];
        }
        for y in 0..h {
            a[y * w + x] = sum * norm;
            let out_i = (y as i32 - r).clamp(0, h as i32 - 1) as usize;
            let in_i = (y as i32 + r + 1).clamp(0, h as i32 - 1) as usize;
            sum += tmp[in_i * w + x] - tmp[out_i * w + x];
        }
    }
}
