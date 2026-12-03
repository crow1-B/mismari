use std::path::{Path, PathBuf};

use ab_glyph::FontArc;

use crate::theme::FontSpec;

pub struct Fonts {
    pub regular: FontArc,
    pub bold: FontArc,
}

const REGULAR_FALLBACKS: &[&str] = &["segoeui.ttf", "arial.ttf", "DejaVuSans.ttf"];
const BOLD_FALLBACKS: &[&str] = &["seguisb.ttf", "segoeuib.ttf", "arialbd.ttf", "DejaVuSans-Bold.ttf"];

impl Fonts {
    /// Loads the theme's fonts, searching `dirs` for bare file names and
    /// falling back to common system fonts.
    pub fn load(spec: &FontSpec, dirs: &[PathBuf]) -> Result<Fonts, String> {
        let regular = std::iter::once(spec.regular.as_str())
            .chain(REGULAR_FALLBACKS.iter().copied())
            .find_map(|n| read_font(n, dirs))
            .ok_or_else(|| format!("no usable font found (tried '{}' and fallbacks)", spec.regular))?;
        let bold = std::iter::once(spec.bold.as_str())
            .chain(BOLD_FALLBACKS.iter().copied())
            .find_map(|n| read_font(n, dirs))
            .unwrap_or_else(|| regular.clone());
        Ok(Fonts { regular, bold })
    }
}

fn read_font(name: &str, dirs: &[PathBuf]) -> Option<FontArc> {
    if name.is_empty() {
        return None;
    }
    let p = Path::new(name);
    let candidates: Vec<PathBuf> = if p.is_absolute() { vec![p.to_path_buf()] } else { dirs.iter().map(|d| d.join(name)).collect() };
    candidates.into_iter().filter_map(|path| std::fs::read(path).ok()).find_map(|bytes| FontArc::try_from_vec(bytes).ok())
}
