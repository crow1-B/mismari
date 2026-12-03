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
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct FontSpec {
    /// File name looked up in the Windows font folders, or an absolute path.
    pub regular: String,
    pub bold: String,
    /// Suggestion text size in pixels at 100% scaling.
    pub size: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct BarStyle {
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
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct BubbleStyle {
    pub size: f32,
    pub on: Rgba,
    pub off: Rgba,
    pub icon: Rgba,
    pub border: Rgba,
    pub border_width: f32,
    pub shadow: bool,
}

impl Theme {
    pub fn from_toml(text: &str) -> Result<Theme, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }
}

fn c(s: &str) -> Rgba {
    Rgba::parse(s).expect("built-in colour")
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            name: "Dark".into(),
            font: FontSpec::default(),
            bar: BarStyle::default(),
            chip: ChipStyle::default(),
            bubble: BubbleStyle::default(),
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
            background: c("#202124F5"),
            border: c("#FFFFFF1A"),
            border_width: 1.0,
            radius: 14.0,
            padding: 4.0,
            shadow: true,
            shadow_color: c("#00000066"),
            shadow_size: 10.0,
            gap_to_caret: 6.0,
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
        }
    }
}

impl Default for BubbleStyle {
    fn default() -> Self {
        BubbleStyle {
            size: 44.0,
            on: c("#3B78F2"),
            off: c("#5F6368"),
            icon: c("#FFFFFF"),
            border: c("#FFFFFF40"),
            border_width: 1.5,
            shadow: true,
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
        for f in ["../../themes/dark.toml", "../../themes/light.toml"] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(f);
            let text = std::fs::read_to_string(&path).unwrap();
            Theme::from_toml(&text).unwrap_or_else(|e| panic!("{f}: {e}"));
        }
    }
}
