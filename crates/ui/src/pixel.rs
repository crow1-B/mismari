//! Hard-edged drawing for the pixel-art themes.

use tiny_skia::{Paint, Pixmap, Rect, Transform};

use crate::draw::RectF;
use crate::theme::Rgba;

pub fn rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, c: Rgba) {
    if c.3 == 0 || w <= 0.0 || h <= 0.0 {
        return;
    }
    let (x0, y0) = (x.round(), y.round());
    let (x1, y1) = ((x + w).round(), (y + h).round());
    let Some(r) = Rect::from_ltrb(x0, y0, x1.max(x0 + 1.0), y1.max(y0 + 1.0)) else { return };
    let mut p = Paint::default();
    p.set_color(c.sk());
    p.anti_alias = false;
    pm.fill_rect(r, &p, Transform::identity(), None);
}

pub fn fill(pm: &mut Pixmap, r: RectF, c: Rgba) {
    rect(pm, r.x, r.y, r.w, r.h, c);
}

/// Thick outline around `r` with the corners left open, like CSS
/// `box-shadow: 0 -w 0, 0 w 0, -w 0 0, w 0 0`.
pub fn notched_outline(pm: &mut Pixmap, r: RectF, w: f32, c: Rgba) {
    rect(pm, r.x - w, r.y, r.w + 2.0 * w, r.h, c);
    rect(pm, r.x, r.y - w, r.w, r.h + 2.0 * w, c);
}

pub fn inset_frame(pm: &mut Pixmap, r: RectF, w: f32, c: Rgba) {
    rect(pm, r.x, r.y, r.w, w, c);
    rect(pm, r.x, r.y + r.h - w, r.w, w, c);
    rect(pm, r.x, r.y, w, r.h, c);
    rect(pm, r.x + r.w - w, r.y, w, r.h, c);
}

pub fn texture(pm: &mut Pixmap, r: RectF, kind: &str, c: Rgba, s: f32) {
    if c.3 == 0 {
        return;
    }
    match kind {
        "knit" => {
            let mut x = r.x;
            while x < r.x + r.w {
                rect(pm, x, r.y, (2.0 * s).min(r.x + r.w - x), r.h, c);
                x += 6.0 * s;
            }
        }
        "scanlines" => {
            let mut y = r.y;
            while y < r.y + r.h {
                rect(pm, r.x, y, r.w, (2.0 * s).min(r.y + r.h - y), c);
                y += 5.0 * s;
            }
        }
        _ => {}
    }
}

pub fn dots(pm: &mut Pixmap, r: RectF, c: Rgba, s: f32) {
    if c.3 == 0 {
        return;
    }
    let (sx, sy) = (30.0 * s, 24.0 * s);
    let d = (2.0 * s).max(1.0);
    let mut row = 0;
    let mut y = r.y + 9.0 * s;
    while y + d <= r.y + r.h {
        let mut x = r.x + 7.0 * s + if row % 2 == 1 { 15.0 * s } else { 0.0 };
        while x + d <= r.x + r.w {
            rect(pm, x, y, d, d, c);
            x += sx;
        }
        y += sy;
        row += 1;
    }
}

pub fn stripe(pm: &mut Pixmap, r: RectF, kind: &str, a: Rgba, b: Rgba, s: f32) {
    match kind {
        "candy" => {
            let seg = 8.0 * s;
            let mut x = r.x;
            let mut i = 0;
            while x < r.x + r.w {
                rect(pm, x, r.y, seg.min(r.x + r.w - x), r.h, if i % 2 == 0 { a } else { b });
                x += seg;
                i += 1;
            }
        }
        "solid" => fill(pm, r, a),
        _ => {}
    }
}

pub fn pennants(pm: &mut Pixmap, x: f32, y: f32, w: f32, c: Rgba, tips: Rgba, s: f32) {
    if c.3 == 0 {
        return;
    }
    let mut px = x;
    while px + 7.0 * s <= x + w {
        rect(pm, px + s, y, 6.0 * s, 3.0 * s, c);
        rect(pm, px + 3.0 * s, y + 3.0 * s, 2.0 * s, 3.0 * s, tips);
        px += 16.0 * s;
    }
}

const SNOW: &[(f32, f32)] = &[(24.0, 8.0), (16.0, 12.0), (40.0, 8.0), (12.0, 12.0), (32.0, 8.0), (20.0, 12.0), (44.0, 8.0), (16.0, 12.0), (30.0, 8.0)];

/// Lumps of snow sitting on top of `body`, reaching up to 12 px above it.
pub fn snow_cap(pm: &mut Pixmap, body: RectF, c: Rgba, s: f32) {
    let mut x = body.x + 6.0 * s;
    let end = body.x + body.w - 6.0 * s;
    let mut i = 0;
    while x < end {
        let (w, h) = SNOW[i % SNOW.len()];
        let w = (w * s).min(end - x);
        rect(pm, x, body.y - h * s, w, h * s, c);
        x += w;
        i += 1;
        if i % SNOW.len() == 0 {
            x += 10.0 * s;
        }
    }
}

/// 7×5 pixel arrow, pointing up or down, centred on (cx, cy).
pub fn arrow(pm: &mut Pixmap, cx: f32, cy: f32, up: bool, c: Rgba, s: f32) {
    let u = (2.0 * s).round().max(1.0);
    let x0 = (cx - 3.5 * u).round();
    let y0 = (cy - 2.0 * u).round();
    for row in 0..4 {
        let (from, len) = (row as f32, 7.0 - 2.0 * row as f32);
        let ry = if up { 3 - row } else { row } as f32;
        rect(pm, x0 + from * u, y0 + ry * u, len * u, u, c);
    }
}

pub fn dashed_hline(pm: &mut Pixmap, x: f32, y: f32, w: f32, c: Rgba, s: f32) {
    if c.3 == 0 {
        return;
    }
    let mut px = x;
    while px < x + w {
        rect(pm, px, y, (6.0 * s).min(x + w - px), (2.0 * s).max(1.0), c);
        px += 10.0 * s;
    }
}

/// A chip with a hard shadow `drop` pixels below it.
pub fn chip(pm: &mut Pixmap, r: RectF, bg: Rgba, drop: f32, drop_color: Rgba) {
    if drop > 0.0 {
        rect(pm, r.x, r.y + drop, r.w, r.h, drop_color);
    }
    fill(pm, r, bg);
}
