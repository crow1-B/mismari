//! Theme files: every colour, size and font the renderer uses.
//! Missing keys fall back to the built-in dark theme, unknown keys are ignored,
//! so old theme files keep working as new options are added.

use serde::Deserialize;

/// RGBA colour written as "#RRGGBB" or "#RRGGBBAA".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub fn parse(s: &str) -> Result<Rgba, String> {
        let h = s.trim().trim_start_matches('#');
        let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).map_err(|_| format!("bad colour '{s}'"));
        match h.len() {
            6 => Ok(Rgba(byte(0)?, byte(2)?, byte(4)?, 255)),
            8 => Ok(Rgba(byte(0)?, byte(2)?, byte(4)?, byte(6)?)),
            _ => Err(format!("bad colour '{s}' (use #RRGGBB or #RRGGBBAA)")),
        }
    }

    pub fn with_alpha_scaled(self, f: f32) -> Rgba {
        Rgba(self.0, self.1, self.2, (self.3 as f32 * f).round().clamp(0.0, 255.0) as u8)
    }

    /// Mixes toward `other` by `t` (0 = self, 1 = other).
    pub fn mix(self, other: Rgba, t: f32) -> Rgba {
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Rgba(m(self.0, other.0), m(self.1, other.1), m(self.2, other.2), m(self.3, other.3))
    }

    pub(crate) fn sk(self) -> tiny_skia::Color {
        tiny_skia::Color::from_rgba8(self.0, self.1, self.2, self.3)
    }
}

impl TryFrom<String> for Rgba {
    type Error = String;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Rgba::parse(&s)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub name: String,
    pub font: FontSpec,
    pub bar: BarStyle,
    pub chip: ChipStyle,
    pub bubble: BubbleStyle,
    pub window: WindowStyle,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct FontSpec {
    /// File name looked up in the Windows font folders, an absolute path, or
    /// one of the fonts built into Mismari: "builtin:pixelify" and
    /// "builtin:pixelify-bold".
    pub regular: String,
    pub bold: String,
    /// Suggestion text size in pixels at 100% scaling.
    pub size: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct BarStyle {
    /// "smooth" (rounded, soft shadow) or "pixel" (hard edges, pixel art).
    pub style: String,
    pub background: Rgba,
    pub border: Rgba,
    pub border_width: f32,
    pub radius: f32,
    pub padding: f32,
    pub shadow: bool,
    pub shadow_color: Rgba,
    pub shadow_size: f32,
    /// Space between the bar and the line you are typing on.
    pub gap_to_caret: f32,

    // Pixel style only.
    /// Size of the decorations (snow, flags, texture, dots) relative to the
    /// rest; 1.0 = one theme pixel is one screen pixel at 100% scaling.
    pub detail: f32,
    /// Thick outline with notched corners.
    pub outline: Rgba,
    pub outline_width: f32,
    /// "none", "knit" (vertical ribs) or "scanlines".
    pub texture: String,
    pub texture_color: Rgba,
    /// Small square dots scattered over the bar; alpha 00 hides them.
    pub dots: Rgba,
    /// Band along the top: "none", "solid" or "candy" (two colours alternating).
    pub stripe: String,
    pub stripe_color: Rgba,
    pub stripe_color2: Rgba,
    pub stripe_height: f32,
    /// Little flags hanging from the stripe; alpha 00 hides them.
    pub pennants: Rgba,
    pub pennant_tips: Rgba,
    /// Lumps of snow sitting on the top edge.
    pub snow_cap: bool,
    /// Coloured caps at both ends; alpha 00 hides them.
    pub end_caps: Rgba,
    pub end_cap_shade: Rgba,
    /// Dashed line between the first row and the others.
    pub row_divider: Rgba,

    // Forged style only.
    /// Bottom colour of the body gradient (top is `background`).
    pub background2: Rgba,
    /// Darker stripes on the leather end caps.
    pub end_cap_stripe: Rgba,
    /// Line under the top band.
    pub band_line: Rgba,
    /// Text carved into a "runes" band.
    pub rune_text: String,
    /// "repeat" fills the band with the text; "once" shows it a single time,
    /// centred (shrinking it a little if the band is too short).
    pub rune_layout: String,
    pub rune_color: Rgba,
    pub rune_glow: Rgba,
    pub rune_size: f32,
    /// The letter written in braces in `rune_text`, like `{ᛊ}`.
    pub rune_accent: Rgba,
    pub rune_accent_glow: Rgba,
    pub rune_accent_scale: f32,
    /// Icicles hanging from the bottom edge; alpha 00 hides them.
    pub icicles: Rgba,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct ChipStyle {
    pub height: f32,
    pub min_width: f32,
    pub max_width: f32,
    pub gap: f32,
    pub radius: f32,
    pub text_padding: f32,
    pub text: Rgba,
    /// Colour of the top suggestion.
    pub best_text: Rgba,
    pub best_bold: bool,
    pub hover_background: Rgba,
    /// Thin separators between suggestions; set alpha to 00 to hide.
    pub divider: Rgba,
    /// Small 1–9 numbers for the Alt+number shortcuts.
    pub show_hints: bool,
    pub hint_text: Rgba,
    pub hint_size: f32,

    /// Chip fill (alpha 00 = none, the smooth look).
    pub background: Rgba,
    pub best_background: Rgba,
    /// Hard shadow under each chip, in pixels (0 = none).
    pub drop: f32,
    pub drop_color: Rgba,
    pub best_drop_color: Rgba,
    pub best_hint_text: Rgba,
    /// "regular" or "pixel" (the built-in Press Start 2P font).
    pub hint_font: String,
    pub expand_background: Rgba,
    pub expand_drop_color: Rgba,
    pub arrow: Rgba,
    /// The "+ Add" chip shown for words Mismari doesn't know.
    pub add_outline: Rgba,
    pub add_text: Rgba,
    pub note_text: Rgba,
    /// Soft glow around the best chip and the expand button; alpha 00 = none.
    pub best_glow: Rgba,
    pub expand_glow: Rgba,
    /// Soft shadow under each chip; alpha 00 = none.
    pub soft_shadow: Rgba,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct BubbleStyle {
    /// "smooth" (round) or "pixel" (square tile with the tablet logo).
    pub style: String,
    pub size: f32,
    pub on: Rgba,
    pub off: Rgba,
    pub icon: Rgba,
    pub border: Rgba,
    pub border_width: f32,
    pub shadow: bool,

    pub frame: Rgba,
    pub tile: Rgba,
    pub tile_off: Rgba,
    pub tile_shade: Rgba,
    pub status_on: Rgba,
    pub status_off: Rgba,
    pub status_outline: Rgba,
    /// Glow around the frame; alpha 00 = none.
    pub glow: Rgba,
}

/// Colours of the Mismari window (dictionary and settings).
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct WindowStyle {
    pub outer: Rgba,
    pub outline: Rgba,
    pub title: Rgba,
    pub title_text: Rgba,
    /// "solid" or "candy".
    pub stripe: String,
    pub stripe_color: Rgba,
    pub stripe_color2: Rgba,
    pub nav: Rgba,
    pub nav_on: Rgba,
    pub nav_text: Rgba,
    pub nav_text_on: Rgba,
    pub body: Rgba,
    pub card: Rgba,
    pub ink: Rgba,
    pub muted: Rgba,
    pub head: Rgba,
    pub line: Rgba,
    pub accent: Rgba,
    pub accent_text: Rgba,
    pub accent_shadow: Rgba,
    pub danger: Rgba,
    /// "none", "snow" (with string lights), "stars" or "embers".
    pub effects: String,
    /// Fonts: built-in names ("builtin:pixelify", "builtin:alegreya",
    /// "builtin:cinzel", ...) or font files.
    pub font: String,
    pub font_bold: String,
    pub heading_font: String,
    pub heading_scale: f32,
    /// Corner rounding of the window and its controls (0 = square pixels).
    pub radius: f32,
    /// Text for the window's rune band; empty = the bar's `rune_text`.
    pub rune_text: String,
}

impl Theme {
    pub fn from_toml(text: &str) -> Result<Theme, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    pub fn is_pixel(&self) -> bool {
        self.bar.style.eq_ignore_ascii_case("pixel")
    }

    pub fn is_forged(&self) -> bool {
        self.bar.style.eq_ignore_ascii_case("forged")
    }
}

fn c(s: &str) -> Rgba {
    Rgba::parse(s).expect("built-in colour")
}

const NONE: Rgba = Rgba(0, 0, 0, 0);

impl Default for Theme {
    fn default() -> Self {
        Theme {
            name: "Midnight".into(),
            font: FontSpec::default(),
            bar: BarStyle::default(),
            chip: ChipStyle::default(),
            bubble: BubbleStyle::default(),
            window: WindowStyle::default(),
        }
    }
}

impl Default for FontSpec {
    fn default() -> Self {
        FontSpec { regular: "segoeui.ttf".into(), bold: "seguisb.ttf".into(), size: 15.0 }
    }
}

impl Default for BarStyle {
    fn default() -> Self {
        BarStyle {
            style: "smooth".into(),
            background: c("#202124F5"),
            border: c("#FFFFFF1A"),
            border_width: 1.0,
            radius: 14.0,
            padding: 4.0,
            shadow: true,
            shadow_color: c("#00000066"),
            shadow_size: 10.0,
            gap_to_caret: 6.0,
            detail: 1.0,
            outline: c("#0B0F22"),
            outline_width: 4.0,
            texture: "none".into(),
            texture_color: NONE,
            dots: NONE,
            stripe: "none".into(),
            stripe_color: NONE,
            stripe_color2: NONE,
            stripe_height: 0.0,
            pennants: NONE,
            pennant_tips: NONE,
            snow_cap: false,
            end_caps: NONE,
            end_cap_shade: NONE,
            row_divider: c("#FFFFFF24"),
            background2: NONE,
            end_cap_stripe: NONE,
            band_line: NONE,
            rune_text: "ᛗᛁᛊᛗᚨᚱᛁ ᛫ ".into(),
            rune_layout: "repeat".into(),
            rune_color: c("#9FDCFF"),
            rune_glow: c("#7FD3FFCC"),
            rune_size: 8.0,
            rune_accent: c("#FFA45C"),
            rune_accent_glow: c("#FF7A2FE6"),
            rune_accent_scale: 1.45,
            icicles: NONE,
        }
    }
}

impl Default for ChipStyle {
    fn default() -> Self {
        ChipStyle {
            height: 34.0,
            min_width: 84.0,
            max_width: 200.0,
            gap: 2.0,
            radius: 10.0,
            text_padding: 18.0,
            text: c("#E3E3E3"),
            best_text: c("#8AB4F8"),
            best_bold: true,
            hover_background: c("#FFFFFF1A"),
            divider: c("#FFFFFF24"),
            show_hints: true,
            hint_text: c("#FFFFFF5C"),
            hint_size: 9.5,
            background: NONE,
            best_background: NONE,
            drop: 0.0,
            drop_color: NONE,
            best_drop_color: NONE,
            best_hint_text: c("#8AB4F8A0"),
            hint_font: "regular".into(),
            expand_background: NONE,
            expand_drop_color: NONE,
            arrow: c("#E3E3E3"),
            add_outline: c("#8AB4F8"),
            add_text: c("#E3E3E3"),
            note_text: c("#FFFFFF80"),
            best_glow: NONE,
            expand_glow: NONE,
            soft_shadow: NONE,
        }
    }
}

impl Default for BubbleStyle {
    fn default() -> Self {
        BubbleStyle {
            style: "smooth".into(),
            size: 44.0,
            on: c("#3B78F2"),
            off: c("#5F6368"),
            icon: c("#FFFFFF"),
            border: c("#FFFFFF40"),
            border_width: 1.5,
            shadow: true,
            frame: c("#0B0F22"),
            tile: c("#2B2E3A"),
            tile_off: c("#3A3F55"),
            tile_shade: c("#1E2028"),
            status_on: c("#3FE07A"),
            status_off: c("#8A8FA3"),
            status_outline: c("#0B0F22"),
            glow: NONE,
        }
    }
}

impl Default for WindowStyle {
    fn default() -> Self {
        WindowStyle {
            outer: c("#15161B"),
            outline: c("#0B0F22"),
            title: c("#2B2E3A"),
            title_text: c("#FFFFFF"),
            stripe: "solid".into(),
            stripe_color: c("#4C7DFF"),
            stripe_color2: c("#4C7DFF"),
            nav: c("#1E2028"),
            nav_on: c("#30333D"),
            nav_text: c("#C9CCD6"),
            nav_text_on: c("#E8E8EE"),
            body: c("#2A2D36"),
            card: c("#30333D"),
            ink: c("#E8E8EE"),
            muted: c("#A3A7B5"),
            head: c("#8FB0FF"),
            line: c("#3C404C"),
            accent: c("#4C7DFF"),
            accent_text: c("#FFFFFF"),
            accent_shadow: c("#2C53B8"),
            danger: c("#FF6B6B"),
            effects: "none".into(),
            font: "builtin:pixelify".into(),
            font_bold: "builtin:pixelify-bold".into(),
            heading_font: "builtin:press-start".into(),
            heading_scale: 1.0,
            radius: 0.0,
            rune_text: String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours() {
        assert_eq!(Rgba::parse("#102030").unwrap(), Rgba(16, 32, 48, 255));
        assert_eq!(Rgba::parse("#10203040").unwrap(), Rgba(16, 32, 48, 64));
        assert!(Rgba::parse("#123").is_err());
    }

    #[test]
    fn partial_theme_uses_defaults() {
        let t = Theme::from_toml("name = \"X\"\n[chip]\ntext = \"#000000\"\n").unwrap();
        assert_eq!(t.name, "X");
        assert_eq!(t.chip.text, Rgba(0, 0, 0, 255));
        assert_eq!(t.chip.height, ChipStyle::default().height);
    }

    #[test]
    fn shipped_themes_parse() {
        for f in ["../../themes/dark.toml", "../../themes/light.toml", "../../themes/christmas.toml", "../../themes/arcade.toml", "../../themes/fimbulwinter.toml"] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(f);
            let text = std::fs::read_to_string(&path).unwrap();
            Theme::from_toml(&text).unwrap_or_else(|e| panic!("{f}: {e}"));
        }
    }
}
