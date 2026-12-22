//! The Mismari logo: the cuneiform sign MI pressed into a clay tablet,
//! drawn as pixel art. ICON32 is traced from the sign; ICON16 is redrawn by
//! hand so the wedges stay readable in the tray.

use tiny_skia::Pixmap;

use crate::pixel;
use crate::theme::Rgba;

pub const ICON16: &[&str] = &[
    ".OOOOOOOOOOOOOO.",
    "OhhhhhhhhhhhhhhO",
    "OhccccccccccccsO",
    "OhccccccccccccsO",
    "OhccccwcwwccccsO",
    "OhcccwllwwwwwcsO",
    "OhccwllcwlllllsO",
    "OhcwllccwwwwwcsO",
    "OhclwcccwlllllsO",
    "OhcclwccwwwwwcsO",
    "OhccclwcwwllllsO",
    "OhcccclllllcccsO",
    "OhccccccccccccsO",
    "OhsssssssssssssO",
    "OhsssssssssssssO",
    ".OOOOOOOOOOOOOO.",
];

pub const ICON32: &[&str] = &[
    "..OOOOOOOOOOOOOOOOOOOOOOOOOOOO..",
    ".OhhhhhhhhhhhhhhhhhhhhhhhhhhhhO.",
    "OhccccccccccccccccccccccccccccsO",
    "OhccccccccccccccccccccccccccccsO",
    "OhccccccccccccccccccccccccccccsO",
    "OhccccccccccccccccccccccccccccsO",
    "OhccccccccccccccccccccccccccccsO",
    "OhccccccccccccccccccccccccccccsO",
    "OhccccccccccccccccccccccccccccsO",
    "OhccccccccccccccccccccccccccccsO",
    "OhccccccccccccccccccccccccccccsO",
    "OhcccccccwwwccccccwwwcccccccccsO",
    "OhcccccccwlwwwwwwwwwwwwwwwwcccsO",
    "OhccccccwwlwwwwwwwwwwwwwwwwlccsO",
    "OhcccccwwllwwlllllwwwlllllllccsO",
    "OhccccwwwlcwwwwwwwwwwwwwwwwcccsO",
    "OhcccwwwllcwwwwwwwwwwwwwwwllccsO",
    "OhcccwwwlccwwwwwllwwwwwllllcccsO",
    "OhccclwwwccwwwwwwwwwwwwwwwwcccsO",
    "OhcccclwwlcwwwllllwwwwwlllllccsO",
    "OhccccclllcllllcccllllllccccccsO",
    "OhccccccccccccccccccccccccccccsO",
    "OhccccccccccccccccccccccccccccsO",
    "OhccccccccccccccccccccccccccccsO",
    "OhccccccccccccccccccccccccccccsO",
    "OhccccccccccccccccccccccccccccsO",
    "OhccccccccccccccccccccccccccccsO",
    "OhccccccccccccccccccccccccccccsO",
    "OhccccccccccccccccccccccccccccsO",
    "OhsssssssssssssssssssssssssssssO",
    ".OssssssssssssssssssssssssssssO.",
    "..OOOOOOOOOOOOOOOOOOOOOOOOOOOO..",
];

fn color(c: u8, gray: bool) -> Option<Rgba> {
    let rgb = match c {
        b'O' => (0x3b, 0x24, 0x14),
        b'c' => (0xc9, 0x8b, 0x52),
        b'h' => (0xe2, 0xa9, 0x6f),
        b's' => (0xa4, 0x6a, 0x3a),
        b'w' => (0x4a, 0x2a, 0x14),
        b'l' => (0xf2, 0xcf, 0x9b),
        _ => return None,
    };
    if gray {
        let y = (rgb.0 as u32 * 30 + rgb.1 as u32 * 59 + rgb.2 as u32 * 11) / 100;
        let y = (y as f32 * 0.85) as u8;
        Some(Rgba(y, y, y, 255))
    } else {
        Some(Rgba(rgb.0, rgb.1, rgb.2, 255))
    }
}

/// Grid best suited to a square of `px` pixels.
pub fn grid_for(px: f32) -> &'static [&'static str] {
    let cover = |n: f32| (px / n).floor() * n;
    if cover(16.0) > cover(32.0) {
        ICON16
    } else {
        ICON32
    }
}

/// Draws the logo `size` pixels wide with its top-left corner at (x, y),
/// using whole-pixel cells so it stays crisp.
pub fn draw(pm: &mut Pixmap, x: f32, y: f32, size: f32, gray: bool) {
    let grid = grid_for(size);
    let n = grid.len() as f32;
    let unit = (size / n).floor().max(1.0);
    let ox = (x + (size - unit * n) / 2.0).round();
    let oy = (y + (size - unit * n) / 2.0).round();
    for (row, line) in grid.iter().enumerate() {
        for (col, b) in line.bytes().enumerate() {
            if let Some(c) = color(b, gray) {
                pixel::rect(pm, ox + col as f32 * unit, oy + row as f32 * unit, unit, unit, c);
            }
        }
    }
}

pub fn render(px: u32, gray: bool) -> Option<Pixmap> {
    let mut pm = Pixmap::new(px, px)?;
    draw(&mut pm, 0.0, 0.0, px as f32, gray);
    Some(pm)
}
