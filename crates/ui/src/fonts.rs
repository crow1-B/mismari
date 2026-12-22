use std::path::{Path, PathBuf};

use ab_glyph::FontArc;

use crate::theme::{FontSpec, Theme};

pub struct Fonts {
    pub regular: FontArc,
    pub bold: FontArc,
    /// Press Start 2P: hint numbers and headings in pixel themes.
    pub pixel: FontArc,
    /// Text of the Mismari window (the theme's `window.font`).
    pub ui: FontArc,
    pub ui_bold: FontArc,
    /// The 1–9 hints on the bar (the theme's `chip.hint_font`).
    pub hint: FontArc,
    /// Headings in the Mismari window (the theme's `window.heading_font`).
    pub heading: FontArc,
    /// Noto Sans Runic, for rune bands.
    pub runes: FontArc,
}

const PIXELIFY: &[u8] = include_bytes!("../../../data/fonts/PixelifySans-Regular.ttf");
const PIXELIFY_BOLD: &[u8] = include_bytes!("../../../data/fonts/PixelifySans-Bold.ttf");
const PRESS_START: &[u8] = include_bytes!("../../../data/fonts/PressStart2P-Regular.ttf");
const CINZEL: &[u8] = include_bytes!("../../../data/fonts/Cinzel-Bold.ttf");
const ALEGREYA: &[u8] = include_bytes!("../../../data/fonts/AlegreyaSans-Regular.ttf");
const ALEGREYA_BOLD: &[u8] = include_bytes!("../../../data/fonts/AlegreyaSans-Bold.ttf");
const RUNIC: &[u8] = include_bytes!("../../../data/fonts/NotoSansRunic-Regular.ttf");

const REGULAR_FALLBACKS: &[&str] = &["segoeui.ttf", "arial.ttf", "DejaVuSans.ttf", "builtin:pixelify"];
const BOLD_FALLBACKS: &[&str] = &["seguisb.ttf", "segoeuib.ttf", "arialbd.ttf", "DejaVuSans-Bold.ttf"];

fn builtin(name: &str) -> Option<FontArc> {
    let bytes = match name.trim().to_ascii_lowercase().as_str() {
        "builtin:pixelify" => PIXELIFY,
        "builtin:pixelify-bold" => PIXELIFY_BOLD,
        "builtin:press-start" => PRESS_START,
        "builtin:cinzel" => CINZEL,
        "builtin:alegreya" => ALEGREYA,
        "builtin:alegreya-bold" => ALEGREYA_BOLD,
        "builtin:runic" => RUNIC,
        _ => return None,
    };
    FontArc::try_from_slice(bytes).ok()
}

impl Fonts {
    /// Loads the theme's fonts, searching `dirs` for bare file names and
    /// falling back to common system fonts, then to the built-in ones.
    pub fn load(spec: &FontSpec, dirs: &[PathBuf]) -> Result<Fonts, String> {
        let regular = std::iter::once(spec.regular.as_str())
            .chain(REGULAR_FALLBACKS.iter().copied())
            .find_map(|n| read_font(n, dirs))
            .ok_or_else(|| format!("no usable font found (tried '{}' and fallbacks)", spec.regular))?;
        let bold = std::iter::once(spec.bold.as_str())
            .chain(BOLD_FALLBACKS.iter().copied())
            .find_map(|n| read_font(n, dirs))
            .unwrap_or_else(|| regular.clone());
        let pixel = builtin("builtin:press-start").ok_or("built-in font is damaged")?;
        let ui = builtin("builtin:pixelify").ok_or("built-in font is damaged")?;
        let ui_bold = builtin("builtin:pixelify-bold").ok_or("built-in font is damaged")?;
        let runes = builtin("builtin:runic").ok_or("built-in font is damaged")?;
        Ok(Fonts { regular: regular.clone(), bold, hint: regular, heading: pixel.clone(), pixel, ui, ui_bold, runes })
    }

    /// Loads everything a theme asks for: bar fonts, hint font, window fonts.
    pub fn for_theme(theme: &Theme, dirs: &[PathBuf]) -> Result<Fonts, String> {
        let mut f = Fonts::load(&theme.font, dirs)?;
        f.hint = match theme.chip.hint_font.trim().to_ascii_lowercase().as_str() {
            "pixel" => f.pixel.clone(),
            "regular" | "" => f.regular.clone(),
            other => read_font(other, dirs).unwrap_or_else(|| f.regular.clone()),
        };
        let w = &theme.window;
        if let Some(x) = read_font(&w.font, dirs) {
            f.ui = x;
        }
        if let Some(x) = read_font(&w.font_bold, dirs) {
            f.ui_bold = x;
        }
        if let Some(x) = read_font(&w.heading_font, dirs) {
            f.heading = x;
        }
        Ok(f)
    }
}

fn read_font(name: &str, dirs: &[PathBuf]) -> Option<FontArc> {
    if name.is_empty() {
        return None;
    }
    if let Some(f) = builtin(name) {
        return Some(f);
    }
    let p = Path::new(name);
    let candidates: Vec<PathBuf> = if p.is_absolute() { vec![p.to_path_buf()] } else { dirs.iter().map(|d| d.join(name)).collect() };
    candidates.into_iter().filter_map(|path| std::fs::read(path).ok()).find_map(|bytes| FontArc::try_from_vec(bytes).ok())
}
