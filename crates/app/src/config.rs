//! Settings (hand-edited config.toml) and app state (state.toml, written by
//! the app). Kept apart so the app never rewrites the user's comments.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const DEFAULT_CONFIG: &str = r#"# Mismari settings. Changes apply as soon as you save this file.

# Letters to type before suggestions appear.
min_chars = 1

# Suggestions when the bar is expanded (3 to 9).
max_suggestions = 9

# Add a space after inserting a suggestion.
append_space = true

# Shortcut that turns suggestions on/off from anywhere.
toggle_hotkey = "Ctrl+Alt+S"

# Shortcut that adds the word at the cursor to your words.
add_word_hotkey = "Ctrl+Alt+A"

# Shortcut that opens the Mismari window.
window_hotkey = "Ctrl+Alt+M"

# Show suggestions when you click into a word or backspace into one
# (works in apps that share their text with Windows accessibility).
suggest_inside_words = true

# Offer "+ Add" for words Mismari doesn't know yet.
offer_add = true

# Use the Christmas theme from Dec 1 to Jan 6, then go back to yours.
seasonal_themes = true

# Size of the suggestion bar: "S", "M" or "L".
text_size = "M"

# Snow, lights and stars in the Mismari window.
window_animations = true

# When the typing position can't be found: "dock" shows the bar at the
# bottom of the screen, "hide" shows nothing.
caret_fallback = "dock"

# Pause while a full-screen app, game or presentation is in front.
pause_in_fullscreen = true

# Also learn from words you type yourself, not only from suggestions you pick.
# Off by default: in password boxes that Windows can't recognise as such,
# what you type could end up in your word list (user_words.tsv).
learn_from_typing = false

# Apps where the bar never appears (exe file names, any letter case).
blocklist = [
    "WindowsTerminal.exe", "cmd.exe", "powershell.exe", "pwsh.exe", "conhost.exe", "mintty.exe",
    "KeePass.exe", "KeePassXC.exe", "1Password.exe", "Bitwarden.exe",
]

# Write a diagnostic log to mismari.log (never contains what you type).
debug_log = false
"#;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct Config {
    pub min_chars: usize,
    pub max_suggestions: usize,
    pub append_space: bool,
    pub toggle_hotkey: String,
    pub add_word_hotkey: String,
    pub window_hotkey: String,
    pub suggest_inside_words: bool,
    pub offer_add: bool,
    pub seasonal_themes: bool,
    pub text_size: String,
    pub window_animations: bool,
    pub caret_fallback: String,
    pub pause_in_fullscreen: bool,
    pub learn_from_typing: bool,
    pub blocklist: Vec<String>,
    pub debug_log: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            min_chars: 1,
            max_suggestions: 9,
            append_space: true,
            toggle_hotkey: "Ctrl+Alt+S".into(),
            add_word_hotkey: "Ctrl+Alt+A".into(),
            window_hotkey: "Ctrl+Alt+M".into(),
            suggest_inside_words: true,
            offer_add: true,
            seasonal_themes: true,
            text_size: "M".into(),
            window_animations: true,
            caret_fallback: "dock".into(),
            pause_in_fullscreen: true,
            learn_from_typing: false,
            blocklist: [
                "WindowsTerminal.exe",
                "cmd.exe",
                "powershell.exe",
                "pwsh.exe",
                "conhost.exe",
                "mintty.exe",
                "KeePass.exe",
                "KeePassXC.exe",
                "1Password.exe",
                "Bitwarden.exe",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
            debug_log: false,
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Config, String> {
        let mut c: Config = toml::from_str(text).map_err(|e| e.to_string())?;
        c.max_suggestions = c.max_suggestions.clamp(3, 9);
        c.min_chars = c.min_chars.clamp(1, 10);
        Ok(c)
    }

    pub fn is_blocked(&self, exe: &str) -> bool {
        !exe.is_empty() && self.blocklist.iter().any(|b| b.eq_ignore_ascii_case(exe))
    }

    pub fn dock_fallback(&self) -> bool {
        !self.caret_fallback.eq_ignore_ascii_case("hide")
    }

    /// 0 = S, 1 = M, 2 = L.
    pub fn text_size_index(&self) -> usize {
        match self.text_size.trim().to_ascii_uppercase().as_str() {
            "S" => 0,
            "L" => 2,
            _ => 1,
        }
    }

    pub fn text_scale(&self) -> f32 {
        [0.85, 1.0, 1.2][self.text_size_index()]
    }
}

/// Sets `key = value` in a config file's text, keeping every comment and
/// the rest of the file as it was. `value` is written as given (a TOML literal).
pub fn set_value(text: &str, key: &str, value: &str) -> String {
    let mut out = String::with_capacity(text.len() + 32);
    let mut done = false;
    for line in text.lines() {
        let t = line.trim_start();
        let is_key = !done
            && t.strip_prefix(key).is_some_and(|rest| rest.trim_start().starts_with('='))
            && !t.starts_with('#');
        if is_key {
            out.push_str(&format!("{key} = {value}"));
            done = true;
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    if !done {
        if !out.ends_with("\n\n") && !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!("{key} = {value}\n"));
    }
    out
}

/// True between Dec 1 and Jan 6.
pub fn christmas_season(month: u32, day: u32) -> bool {
    month == 12 || (month == 1 && day <= 6)
}

/// Theme files from an older Mismari that the user never edited; these are
/// replaced with the current version on start.
const OLD_SHIPPED: &[u64] = &[0x65ff_0a11_35c7_f7d1, 0xef57_d173_e924_3a12, 0xf7e7_37a4_8c5e_e456, 0x5896_2fd1_a99b_a7cb, 0x07c5_3961_c34c_10ca];

fn fnv(text: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes().filter(|b| *b != b'\r') {
        h ^= b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub key: String,
}

/// Parses "Ctrl+Alt+S" style shortcuts.
pub fn parse_hotkey(s: &str) -> Option<Hotkey> {
    let mut h = Hotkey::default();
    for part in s.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => h.ctrl = true,
            "alt" => h.alt = true,
            "shift" => h.shift = true,
            "win" | "windows" => h.win = true,
            _ if h.key.is_empty() => h.key = part.to_string(),
            _ => return None,
        }
    }
    (!h.key.is_empty() && (h.ctrl || h.alt || h.win)).then_some(h)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub enabled: bool,
    pub theme: String,
    pub bubble_visible: bool,
    pub bubble_x: Option<i32>,
    pub bubble_y: Option<i32>,
}

impl Default for State {
    fn default() -> Self {
        State { enabled: true, theme: "dark".into(), bubble_visible: true, bubble_x: None, bubble_y: None }
    }
}

/// Where everything lives (normally %APPDATA%\Mismari).
#[derive(Debug, Clone)]
pub struct Paths {
    pub dir: PathBuf,
}

impl Paths {
    pub fn config(&self) -> PathBuf {
        self.dir.join("config.toml")
    }
    pub fn state(&self) -> PathBuf {
        self.dir.join("state.toml")
    }
    pub fn words(&self) -> PathBuf {
        self.dir.join("user_words.tsv")
    }
    pub fn log(&self) -> PathBuf {
        self.dir.join("mismari.log")
    }
    pub fn themes(&self) -> PathBuf {
        self.dir.join("themes")
    }
    pub fn theme(&self, name: &str) -> PathBuf {
        self.themes().join(format!("{name}.toml"))
    }

    /// Creates the folder and default files on first run; never overwrites.
    pub fn ensure_defaults(&self, themes: &[(&str, &str)]) -> std::io::Result<()> {
        std::fs::create_dir_all(self.themes())?;
        write_if_missing(&self.config(), DEFAULT_CONFIG)?;
        for (name, text) in themes {
            let path = self.theme(name);
            let stale = std::fs::read_to_string(&path).is_ok_and(|old| OLD_SHIPPED.contains(&fnv(&old)));
            if stale {
                std::fs::write(&path, text)?;
            } else {
                write_if_missing(&path, text)?;
            }
        }
        Ok(())
    }

    /// Theme names (file stems) in the themes folder: the built-in ones
    /// first, then the rest alphabetically.
    pub fn theme_names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.themes())
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("toml")))
                    .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let rank = |n: &str| ["christmas", "arcade", "fimbulwinter", "dark", "light"].iter().position(|b| *b == n).unwrap_or(99);
        names.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.cmp(b)));
        names
    }
}

fn write_if_missing(path: &Path, text: &str) -> std::io::Result<()> {
    if !path.exists() {
        std::fs::write(path, text)?;
    }
    Ok(())
}

pub fn load_state(path: &Path) -> State {
    std::fs::read_to_string(path).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
}

pub fn save_state(path: &Path, s: &State) {
    if let Ok(text) = toml::to_string(s) {
        let _ = std::fs::write(path, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_file_matches_defaults() {
        assert_eq!(Config::parse(DEFAULT_CONFIG).unwrap(), Config::default());
    }

    #[test]
    fn clamps_and_blocklist() {
        let c = Config::parse("max_suggestions = 50\nblocklist = [\"Code.exe\"]").unwrap();
        assert_eq!(c.max_suggestions, 9);
        assert!(c.is_blocked("code.EXE"));
        assert!(!c.is_blocked(""));
    }

    #[test]
    fn hotkeys() {
        let h = parse_hotkey("Ctrl+Alt+S").unwrap();
        assert!(h.ctrl && h.alt && !h.shift && h.key == "S");
        assert!(parse_hotkey("S").is_none());
        assert!(parse_hotkey("Ctrl+A+B").is_none());
    }

    #[test]
    fn edits_keep_comments() {
        let text = "# hello\nappend_space = true\n# append_space = x\nlearn_from_typing = false\n";
        let out = set_value(text, "append_space", "false");
        assert_eq!(out, "# hello\nappend_space = false\n# append_space = x\nlearn_from_typing = false\n");
        let out = set_value(&out, "text_size", "\"L\"");
        assert!(out.ends_with("\ntext_size = \"L\"\n"));
        assert_eq!(Config::parse(&out).unwrap().text_size_index(), 2);
        let out = set_value("text_sizes = 1\n", "text_size", "\"S\"");
        assert!(out.contains("text_sizes = 1") && out.contains("text_size = \"S\""));
    }

    #[test]
    fn season() {
        assert!(christmas_season(12, 1) && christmas_season(1, 6) && !christmas_season(1, 7) && !christmas_season(11, 30));
    }

    #[test]
    fn old_themes_are_recognised() {
        assert_eq!(fnv("a\r\nb"), fnv("a\nb"));
    }

    #[test]
    fn state_roundtrip() {
        let s = State { bubble_x: Some(10), ..State::default() };
        let back: State = toml::from_str(&toml::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }
}
