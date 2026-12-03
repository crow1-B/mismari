//! Floating toggle icon and the tray icon (same artwork, different sizes).

use tiny_skia::Pixmap;

use crate::draw::{self, RectF};
use crate::fonts::Fonts;
use crate::theme::{Rgba, Theme};

/// Window size and the shadow margin around the circle.
pub fn bubble_metrics(theme: &Theme, scale: f32) -> (u32, f32) {
    let d = theme.bubble.size * scale;
    let m = if theme.bubble.shadow { (8.0 * scale).ceil() } else { 1.0 };
    ((d + 2.0 * m).ceil() as u32, m)
}

pub fn render_bubble(theme: &Theme, fonts: &Fonts, scale: f32, on: bool, hover: bool) -> Option<Pixmap> {
    let (size, m) = bubble_metrics(theme, scale);
    let mut pm = Pixmap::new(size, size)?;
    let d = theme.bubble.size * scale;
    let circle = RectF::new(m, m, d, d);
    if theme.bubble.shadow {
        let sh = Rgba(0, 0, 0, 90);
        for i in 0..6 {
            let t = (i + 1) as f32 / 6.0;
            let spread = 6.0 * scale * t;
            if let Some(p) = draw::circle(circle.cx(), circle.cy() + 1.5 * scale, d / 2.0 + spread) {
                draw::fill_path(&mut pm, &p, sh.with_alpha_scaled((1.0 - t).powi(2) * 0.4));
            }
        }
    }
    paint_icon(&mut pm, theme, fonts, circle, on, hover);
    Some(pm)
}

/// Square icon of `px` pixels for the tray.
pub fn render_icon(theme: &Theme, fonts: &Fonts, px: u32, on: bool) -> Option<Pixmap> {
    let mut pm = Pixmap::new(px, px)?;
    let r = RectF::new(0.5, 0.5, px as f32 - 1.0, px as f32 - 1.0);
    paint_icon(&mut pm, theme, fonts, r, on, false);
    Some(pm)
}

fn paint_icon(pm: &mut Pixmap, theme: &Theme, fonts: &Fonts, r: RectF, on: bool, hover: bool) {
    let st = &theme.bubble;
    let d = r.w;
    let mut fill = if on { st.on } else { st.off };
    if hover {
        fill = fill.mix(Rgba(255, 255, 255, fill.3), 0.12);
    }
    if let Some(p) = draw::circle(r.cx(), r.cy(), d / 2.0) {
        draw::fill_path(pm, &p, fill);
    }
    let bw = st.border_width * d / st.size.max(1.0);
    if let Some(p) = draw::circle(r.cx(), r.cy(), d / 2.0 - bw / 2.0) {
        draw::stroke_path(pm, &p, st.border, bw);
    }
    // "Aa" when there is room, "A" at tray sizes.
    let (text, px) = if d >= 28.0 { ("Aa", d * 0.40) } else { ("A", d * 0.62) };
    let icon = if on { st.icon } else { st.icon.with_alpha_scaled(0.75) };
    draw::draw_text_centered(pm, &fonts.bold, px, text, RectF::new(r.x, r.y - d * 0.02, r.w, r.h), icon);
    if !on {
        let k = d * 0.24;
        draw::line(pm, &[(r.cx() - k, r.cy() + k), (r.cx() + k, r.cy() - k)], icon, (d * 0.07).max(1.5));
    }
}
