//! Renders the bar and bubble to PNGs for checking a theme without Windows.
//! cargo run -p ui --example preview -- <theme.toml> <regular.ttf> <bold.ttf> <out_dir>
use std::path::PathBuf;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let theme = ui::Theme::from_toml(&std::fs::read_to_string(&a[0]).unwrap()).unwrap();
    let mut spec = theme.font.clone();
    spec.regular = a[1].clone();
    spec.bold = a[2].clone();
    let fonts = ui::Fonts::load(&spec, &[]).unwrap();
    let out = PathBuf::from(&a[3]);
    std::fs::create_dir_all(&out).unwrap();
    let words: Vec<String> = ["receive", "received", "relieve", "receives", "relieved", "receiver", "believe", "receivers", "relieves"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let scale = 1.5;
    for (name, expanded, bottom, hover) in [
        ("bar", false, true, None),
        ("bar_hover", false, true, Some(ui::Hit::Word(1))),
        ("bar_expanded_up", true, true, Some(ui::Hit::Word(4))),
        ("bar_expanded_down", true, false, None),
    ] {
        let l = ui::bar::layout(&theme, &fonts, scale, &words, expanded, bottom);
        ui::bar::render(&theme, &fonts, &l, &words, hover).unwrap().save_png(out.join(format!("{name}.png"))).unwrap();
    }
    let two = vec!["the".to_string(), "they".to_string()];
    let l = ui::bar::layout(&theme, &fonts, scale, &two, false, true);
    ui::bar::render(&theme, &fonts, &l, &two, None).unwrap().save_png(out.join("bar_two.png")).unwrap();
    for (name, on) in [("bubble_on", true), ("bubble_off", false)] {
        ui::bubble::render_bubble(&theme, &fonts, scale, on, false).unwrap().save_png(out.join(format!("{name}.png"))).unwrap();
    }
    ui::bubble::render_icon(&theme, &fonts, 24, true).unwrap().save_png(out.join("tray24.png")).unwrap();
}
