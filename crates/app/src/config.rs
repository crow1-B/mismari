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
            write_if_missing(&self.theme(name), text)?;
        }
        Ok(())
    }

    /// Theme names (file stems) in the themes folder, sorted.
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
        names.sort();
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
    fn state_roundtrip() {
        let s = State { bubble_x: Some(10), ..State::default() };
        let back: State = toml::from_str(&toml::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }
}
