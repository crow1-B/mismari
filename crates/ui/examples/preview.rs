//! Renders the bar, bubble and tray icon of every theme to PNGs, for checking
//! a design without Windows.
//! cargo run -p ui --example preview -- <out_dir> [regular.ttf bold.ttf]
use std::path::PathBuf;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let out = PathBuf::from(&a[0]);
    std::fs::create_dir_all(&out).unwrap();
    let themes = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let words: Vec<String> = ["specific", "specifically", "specify", "specification", "specifics", "specified", "specifies", "specifying", "specificity"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let scale = 1.5;
    for name in ["christmas", "arcade", "dark", "light", "fimbulwinter"] {
        let mut theme = ui::Theme::from_toml(&std::fs::read_to_string(themes.join(format!("{name}.toml"))).unwrap()).unwrap();
        if !theme.font.regular.starts_with("builtin:") && a.len() >= 3 {
            theme.font.regular = a[1].clone();
            theme.font.bold = a[2].clone();
        }
        let fonts = ui::Fonts::for_theme(&theme, &[]).unwrap();
        for (tag, expanded, bottom, hover, add) in [
            ("bar", false, true, None, None),
            ("bar_hover", false, true, Some(ui::Hit::Word(1)), None),
            ("bar_expanded_up", true, true, Some(ui::Hit::Word(4)), None),
            ("bar_expanded_down", true, false, None, None),
            ("bar_add", false, true, Some(ui::Hit::Add), Some("Yggdrasil")),
        ] {
            let l = ui::bar::layout(&theme, &fonts, scale, &words, expanded, bottom, add);
            ui::bar::render(&theme, &fonts, &l, &words, hover).unwrap().save_png(out.join(format!("{name}_{tag}.png"))).unwrap();
        }
        for (tag, on) in [("bubble_on", true), ("bubble_off", false)] {
            ui::bubble::render_bubble(&theme, &fonts, scale, on, false).unwrap().save_png(out.join(format!("{name}_{tag}.png"))).unwrap();
        }
    }
    for px in [16, 20, 24, 32, 48] {
        ui::icon::render(px, false).unwrap().save_png(out.join(format!("tray{px}.png"))).unwrap();
    }
}
