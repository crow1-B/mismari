//! Floating toggle icon and the tray icon. Both carry the Mismari logo, the
//! clay tablet; only the frame around it follows the theme.

use tiny_skia::Pixmap;

use crate::draw::{self, RectF};
use crate::fonts::Fonts;
use crate::theme::{Rgba, Theme};
use crate::{forged, icon, pixel};

fn is_pixel(theme: &Theme) -> bool {
    theme.bubble.style.eq_ignore_ascii_case("pixel")
}

fn is_forged(theme: &Theme) -> bool {
    theme.bubble.style.eq_ignore_ascii_case("forged")
}

/// Window size and the margin around the visible icon.
pub fn bubble_metrics(theme: &Theme, scale: f32) -> (u32, f32) {
    let d = (theme.bubble.size * scale).round();
    let m = if is_forged(theme) {
        (12.0 * scale).round() + 2.0
    } else if is_pixel(theme) {
        (6.0 * scale).round() + 2.0
    } else if theme.bubble.shadow {
        (8.0 * scale).ceil()
    } else {
        1.0
    };
    ((d + 2.0 * m).ceil() as u32, m)
}

pub fn render_bubble(theme: &Theme, _fonts: &Fonts, scale: f32, on: bool, hover: bool) -> Option<Pixmap> {
    let (size, m) = bubble_metrics(theme, scale);
    let mut pm = Pixmap::new(size, size)?;
    let d = (theme.bubble.size * scale).round();
    let r = RectF::new(m, m, d, d);
    if is_forged(theme) {
        paint_forged(&mut pm, theme, r, scale, on, hover);
    } else if is_pixel(theme) {
        paint_pixel(&mut pm, theme, r, scale, on, hover);
    } else {
        paint_smooth(&mut pm, theme, r, scale, on, hover);
    }
    Some(pm)
}

fn paint_pixel(pm: &mut Pixmap, theme: &Theme, r: RectF, s: f32, on: bool, hover: bool) {
    let st = &theme.bubble;
    let b = &theme.bar;
    let d = s * b.detail.clamp(0.3, 3.0);
    let ow = (b.outline_width * s).round().max(2.0);
    pixel::notched_outline(pm, r, ow, st.frame);
    let mut tile = if on { st.tile } else { st.tile_off };
    if hover {
        tile = tile.mix(Rgba(255, 255, 255, 255), 0.1);
    }
    pixel::fill(pm, r, tile);
    if on {
        pixel::texture(pm, r, &b.texture, b.texture_color, d);
        pixel::dots(pm, r, b.dots, d);
    }
    let shade = (5.0 * d).round();
    pixel::rect(pm, r.x, r.y + r.h - shade, r.w, shade, if on { st.tile_shade } else { st.tile_shade.mix(Rgba(60, 60, 70, 255), 0.6) });
    let logo = (r.w * 0.8).round();
    icon::draw(pm, r.cx() - logo / 2.0, r.cy() - logo / 2.0 - shade / 3.0, logo, !on);
    let dot = (10.0 * s).round();
    let edge = (2.0 * s).round().max(1.0);
    let dx = r.x + r.w - dot + (4.0 * s).round();
    let dy = r.y + r.h - dot + (4.0 * s).round();
    pixel::rect(pm, dx - edge, dy - edge, dot + 2.0 * edge, dot + 2.0 * edge, st.status_outline);
    pixel::rect(pm, dx, dy, dot, dot, if on { st.status_on } else { st.status_off });
}

fn paint_forged(pm: &mut Pixmap, theme: &Theme, r: RectF, s: f32, on: bool, hover: bool) {
    let st = &theme.bubble;
    let b = &theme.bar;
    let radius = 7.0 * s;
    let fw = (2.0 * s).max(1.0);
    if on {
        forged::glow(pm, r, radius, st.glow, 9.0 * s);
    } else if theme.bar.shadow {
        draw::shadow(pm, r, radius, 6.0 * s, Rgba(0, 0, 0, 120));
    }
    let frame = if on { st.frame } else { Rgba(0x4b, 0x55, 0x60, 255) };
    draw::fill_rrect(pm, RectF::new(r.x - fw, r.y - fw, r.w + 2.0 * fw, r.h + 2.0 * fw), radius + fw, frame);
    let (top, bottom) = if on { (b.background, b.background2) } else { (st.tile_off, st.tile_off) };
    let mut top = top;
    if hover {
        top = top.mix(Rgba(255, 255, 255, 255), 0.12);
    }
    forged::fill_rrect_v(pm, r, radius, top, bottom, None);
    if let Some(mask) = forged::rrect_mask(pm, r, radius) {
        let shade = (3.0 * s).round();
        forged::rect_in(pm, r.x, r.y + r.h - shade, r.w, shade, st.tile_shade, Some(&mask));
    }
    let logo = (r.w * 0.76).round();
    icon::draw(pm, r.cx() - logo / 2.0, r.cy() - logo / 2.0 - s, logo, !on);
    let dot = 8.0 * s;
    let (cx, cy) = (r.x + r.w + 1.5 * s, r.y + r.h + 1.5 * s);
    let col = if on { st.status_on } else { st.status_off };
    if on {
        forged::glow(pm, RectF::new(cx - dot / 2.0, cy - dot / 2.0, dot, dot), dot / 2.0, col.with_alpha_scaled(0.6), 5.0 * s);
    }
    if let Some(p) = draw::circle(cx, cy, dot / 2.0 + 2.0 * s) {
        draw::fill_path(pm, &p, st.status_outline);
    }
    if let Some(p) = draw::circle(cx, cy, dot / 2.0) {
        draw::fill_path(pm, &p, col);
    }
}

fn paint_smooth(pm: &mut Pixmap, theme: &Theme, r: RectF, s: f32, on: bool, hover: bool) {
    let st = &theme.bubble;
    let d = r.w;
    if st.shadow {
        let sh = Rgba(0, 0, 0, 90);
        for i in 0..6 {
            let t = (i + 1) as f32 / 6.0;
            let spread = 6.0 * s * t;
            if let Some(p) = draw::circle(r.cx(), r.cy() + 1.5 * s, d / 2.0 + spread) {
                draw::fill_path(pm, &p, sh.with_alpha_scaled((1.0 - t).powi(2) * 0.4));
            }
        }
    }
    let mut fill = if on { st.on } else { st.off };
    if hover {
        fill = fill.mix(Rgba(255, 255, 255, fill.3), 0.12);
    }
    if let Some(p) = draw::circle(r.cx(), r.cy(), d / 2.0) {
        draw::fill_path(pm, &p, fill);
    }
    let bw = st.border_width * s;
    if let Some(p) = draw::circle(r.cx(), r.cy(), d / 2.0 - bw / 2.0) {
        draw::stroke_path(pm, &p, st.border, bw);
    }
    let logo = (d * 0.62).round();
    icon::draw(pm, r.cx() - logo / 2.0, r.cy() - logo / 2.0, logo, !on);
}

/// Square icon of `px` pixels for the tray: the logo, grey when off.
pub fn render_icon(_theme: &Theme, _fonts: &Fonts, px: u32, on: bool) -> Option<Pixmap> {
    icon::render(px, !on)
}
