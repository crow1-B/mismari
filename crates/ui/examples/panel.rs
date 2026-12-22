use ui::panel::*;

fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).unwrap());
    std::fs::create_dir_all(&out).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let themes: Vec<ui::Theme> = ["christmas", "arcade", "fimbulwinter", "dark", "light"]
        .iter()
        .map(|n| ui::Theme::from_toml(&std::fs::read_to_string(dir.join(format!("{n}.toml"))).unwrap()).unwrap())
        .collect();
    let cards: Vec<ThemeCard> = themes.iter().map(|t| ThemeCard { theme: t }).collect();
    let words: Vec<WordRow> = [("Furat", Tag::Name), ("Yggdrasil", Tag::Word), ("Baradox", Tag::Name), ("Mismari", Tag::Name), ("tailscale", Tag::Word), ("babylon", Tag::Learned), ("laravel", Tag::Word), ("rustacean", Tag::Learned)]
        .iter()
        .map(|(w, t)| WordRow { word: w.to_string(), tag: *t })
        .collect();
    let blocked = vec!["gonna".to_string(), "teh".to_string()];
    let toggles: Vec<Toggle> = [
        ("Start with Windows", "Open Mismari when you sign in", true),
        ("Suggest inside words", "Click into a word or backspace to it to see its other forms", true),
        ("Seasonal themes", "Christmas theme from Dec 1 to Jan 6, then back to yours", true),
        ("Learn words I type", "Words you type twice join your list", false),
        ("Pause in full screen", "Hide while games and videos are full screen", true),
        ("Add a space after a pick", "Picking a word also types a space", true),
    ]
    .iter()
    .map(|(l, h, o)| Toggle { label: l.to_string(), hint: h.to_string(), on: *o })
    .collect();
    for (ti, theme) in themes.iter().enumerate() {
        let fonts = ui::Fonts::for_theme(theme, &[std::path::PathBuf::from("/usr/share/fonts/truetype/dejavu")]).unwrap();
        for (tab, tag, draft) in [(Tab::Words, "words", "Yggdr"), (Tab::Look, "look", ""), (Tab::General, "general", "")] {
            let v = PanelView {
                tab,
                enabled: true,
                words: &words,
                blocked: &blocked,
                draft,
                caret: draft.chars().count(),
                focused: !draft.is_empty(),
                scroll: 0.0,
                themes: &cards,
                current_theme: ti,
                text_size: 1,
                effects: true,
                toggles: &toggles,
                hover: Some(PanelHit::Remove(1)),
                time: 1.3,
                flash_row: Some((0, 0.1)),
                notice: Some("Added \u{201c}Furat\u{201d}"),
                shortcuts: "Alt+1…9 pick · Alt+0 expand · Esc hide · Ctrl+Alt+S on/off · Ctrl+Alt+A add the word at the cursor · Ctrl+Alt+M open this window",
            };
            let f = render(theme, &fonts, 1.0, &v).unwrap();
            f.pixmap.save_png(out.join(format!("{ti}_{tag}.png"))).unwrap();
        }
    }
}
