//! The Mismari window: dictionary, look and general settings.

use std::time::Instant;

use platform_win::window::{self, Event, Window};
use platform_win::{sys, vk};
use ui::panel::{self, PanelCache, PanelFrame, PanelHit, PanelView, Tab, Tag, ThemeCard, Toggle, WordRow};
use ui::Theme;

use super::{load_theme, mtime, with_app, App, APP_NAME, TIMER_ANIM, TIMER_PAINT};
use crate::log::log;

const FRAME_MS: u32 = 150;
const SHORTCUTS: &str = "Alt+1…9 pick a suggestion · Alt+0 show more · Esc hide the bar · right-click a suggestion to never see it again";

pub struct PanelUi {
    win: Window,
    visible: bool,
    tab: Tab,
    draft: String,
    caret: usize,
    focused: bool,
    scroll: f32,
    hover: Option<PanelHit>,
    pressed: Option<PanelHit>,
    tracking: bool,
    frame: Option<PanelFrame>,
    opened: Instant,
    flash: Option<(String, Instant)>,
    notice: Option<(String, Instant)>,
    themes: Vec<(String, Theme)>,
    rows: Vec<WordRow>,
    blocked: Vec<String>,
    scale: f32,
    pos: (i32, i32),
    autostart: bool,
    cache: PanelCache,
    dirty: bool,
}

impl PanelUi {
    pub fn new(win: Window) -> PanelUi {
        PanelUi {
            win,
            visible: false,
            tab: Tab::Words,
            draft: String::new(),
            caret: 0,
            focused: false,
            scroll: 0.0,
            hover: None,
            pressed: None,
            tracking: false,
            frame: None,
            opened: Instant::now(),
            flash: None,
            notice: None,
            themes: Vec::new(),
            rows: Vec::new(),
            blocked: Vec::new(),
            scale: 1.0,
            pos: (0, 0),
            autostart: false,
            cache: PanelCache::default(),
            dirty: false,
        }
    }

    pub fn hide(&mut self) {
        if self.visible {
            self.win.hide();
        }
        self.visible = false;
        self.focused = false;
        window::set_text_cursor(false);
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        self.visible && self.win.rect().contains(x, y)
    }

    /// The window is open and is the one you are typing in.
    pub fn in_front(&self) -> bool {
        self.visible && sys::foreground() == self.win.raw()
    }

    pub fn is_window(&self, hwnd: isize) -> bool {
        hwnd == self.win.raw()
    }

    pub fn word_added(&mut self, word: &str) {
        self.flash = Some((word.to_ascii_lowercase(), Instant::now()));
        self.notice(&format!("Added \u{201c}{word}\u{201d}"));
    }

    pub fn notice(&mut self, text: &str) {
        self.notice = Some((text.to_string(), Instant::now()));
    }

    fn insert(&mut self, text: &str) {
        let mut chars: Vec<char> = self.draft.chars().collect();
        let at = self.caret.min(chars.len());
        let add: Vec<char> = text.chars().filter(|c| !c.is_control()).take(40usize.saturating_sub(chars.len())).collect();
        let n = add.len();
        chars.splice(at..at, add);
        self.draft = chars.into_iter().collect();
        self.caret = at + n;
    }

    fn delete(&mut self, forward: bool) {
        let mut chars: Vec<char> = self.draft.chars().collect();
        let at = self.caret.min(chars.len());
        if forward && at < chars.len() {
            chars.remove(at);
        } else if !forward && at > 0 {
            chars.remove(at - 1);
            self.caret = at - 1;
        }
        self.draft = chars.into_iter().collect();
    }
}

/// File dialogs run their own message loop, so they are shown without
/// holding the app (like the menu).
pub fn import_words() {
    let Some(owner) = with_app(|a| a.panel.win.raw()) else { return };
    let Some(path) = sys::open_file_dialog(owner) else { return };
    let text = match std::fs::read(&path) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) => {
            with_app(|a| a.panel.notice(&format!("Couldn't read the file: {e}")));
            return;
        }
    };
    with_app(|a| {
        let mut n = 0;
        for line in text.lines() {
            let word = line.split(['\t', ',', ';']).next().unwrap_or("").trim().trim_start_matches('\u{feff}');
            if word.is_empty() || word.starts_with('#') || a.engine.user().is_added(word) {
                continue;
            }
            if a.engine.add_word(word) {
                n += 1;
            }
        }
        a.user_dirty = true;
        a.save_words();
        a.panel.notice(&format!("Imported {n} word{}", if n == 1 { "" } else { "s" }));
        a.paint_panel();
    });
}

/// The system's window-move loop is modal too.
pub fn move_panel() {
    let Some(win) = with_app(|a| a.panel.win) else { return };
    win.begin_move();
    with_app(|a| {
        let r = a.panel.win.rect();
        a.panel.pos = (r.left, r.top);
    });
}

pub fn export_words() {
    let Some((owner, list)) = with_app(|a| (a.panel.win.raw(), a.engine.user().added_words().map(String::from).collect::<Vec<_>>())) else {
        return;
    };
    let Some(path) = sys::save_file_dialog(owner, "Mismari words.txt") else { return };
    let mut text = list.join("\r\n");
    text.push_str("\r\n");
    let msg = match std::fs::write(&path, text) {
        Ok(()) => format!("Saved {} words to {}", list.len(), path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()),
        Err(e) => format!("Couldn't save: {e}"),
    };
    with_app(|a| {
        a.panel.notice(&msg);
        a.paint_panel();
    });
}

impl App {
    pub(super) fn open_panel(&mut self, tab: Option<Tab>) {
        let p = &mut self.panel;
        if let Some(t) = tab {
            p.tab = t;
        }
        if p.tab == Tab::Words {
            p.focused = true;
        }
        if !p.visible {
            let (cx, cy) = sys::cursor_pos();
            let wa = sys::work_area(cx, cy);
            p.scale = sys::scale_at(cx, cy);
            let (w, h) = panel::size(p.scale);
            p.pos = (wa.left + (wa.width() - w as i32) / 2, wa.top + (wa.height() - h as i32) / 2);
            p.opened = Instant::now();
        }
        self.load_panel_data();
        self.paint_panel_now();
        self.panel.visible = true;
        self.panel.win.show_active();
        self.main.set_timer(TIMER_ANIM, FRAME_MS);
        log("window opened");
    }

    fn load_panel_data(&mut self) {
        self.panel.autostart = sys::autostart_enabled(APP_NAME);
        let names = self.paths.theme_names();
        self.panel.themes = names.iter().filter_map(|n| load_theme(&self.paths, n).ok().map(|t| (n.clone(), t))).collect();
        self.refresh_rows();
    }

    fn refresh_rows(&mut self) {
        let u = self.engine.user();
        let mut rows: Vec<WordRow> = u
            .added_words()
            .map(|w| WordRow { word: w.to_string(), tag: if w.bytes().any(|b| b.is_ascii_uppercase()) { Tag::Name } else { Tag::Word } })
            .collect();
        let mut learned: Vec<&str> = u.learned_words().collect();
        learned.sort();
        rows.extend(learned.into_iter().map(|w| WordRow { word: w.to_string(), tag: Tag::Learned }));
        let mut blocked: Vec<String> = u.blocked_words().map(String::from).collect();
        blocked.sort();
        self.panel.rows = rows;
        self.panel.blocked = blocked;
    }

    /// Something the window shows changed (words, settings, theme).
    pub(super) fn panel_changed(&mut self) {
        if self.panel.visible {
            self.load_panel_data();
            self.paint_panel();
        }
    }

    pub(super) fn panel_tick(&mut self) {
        if !self.panel.visible {
            self.main.kill_timer(TIMER_ANIM);
            return;
        }
        if self.panel.win.is_minimized() {
            return;
        }
        let front = sys::foreground() == self.panel.win.raw();
        let animated = front && self.panel.frame.as_ref().is_some_and(|f| f.animated);
        let notice_live = self.panel.notice.as_ref().is_some_and(|(_, t)| t.elapsed().as_secs_f32() < 4.0);
        if animated || notice_live || self.panel.notice.is_some() {
            if !notice_live {
                self.panel.notice = None;
            }
            self.paint_panel_now();
        }
    }

    fn toggles(&self) -> Vec<Toggle> {
        let t = |label: &str, hint: &str, on: bool| Toggle { label: label.into(), hint: hint.into(), on };
        vec![
            t("Start with Windows", "Open Mismari when you sign in", self.panel.autostart),
            t("Suggest inside words", "Click into a word or backspace to it to see its other forms", self.cfg.suggest_inside_words),
            t("Seasonal themes", "Christmas theme from Dec 1 to Jan 6, then back to yours", self.cfg.seasonal_themes),
            t("Learn words I type", "Words you type twice join your list", self.cfg.learn_from_typing),
            t("Pause in full screen", "Hide while games and videos are full screen", self.cfg.pause_in_fullscreen),
            t("Add a space after a pick", "Picking a word also types a space", self.cfg.append_space),
        ]
    }

    /// Asks for a repaint soon. Mouse moves and key presses can arrive far
    /// faster than frames are worth drawing, so they are folded into one.
    pub(super) fn paint_panel(&mut self) {
        if !self.panel.dirty {
            self.panel.dirty = true;
            self.main.set_timer(TIMER_PAINT, 15);
        }
    }

    pub(super) fn paint_timer(&mut self) {
        self.main.kill_timer(TIMER_PAINT);
        if self.panel.dirty {
            self.paint_panel_now();
        }
    }

    pub(super) fn paint_panel_now(&mut self) {
        self.panel.dirty = false;
        let toggles = self.toggles();
        let shortcuts = format!(
            "{} turn on/off · {} add the word at the cursor · {} open this window · {}",
            self.cfg.toggle_hotkey, self.cfg.add_word_hotkey, self.cfg.window_hotkey, SHORTCUTS
        );
        let p = &mut self.panel;
        if p.visible {
            let r = p.win.rect();
            p.pos = (r.left, r.top);
        }
        let cards: Vec<ThemeCard> = p.themes.iter().map(|(_, t)| ThemeCard { theme: t }).collect();
        let current = p.themes.iter().position(|(id, _)| *id == self.theme_id).unwrap_or(usize::MAX);
        let flash = p.flash.as_ref().and_then(|(w, t)| {
            let i = p.rows.iter().position(|r| r.word.eq_ignore_ascii_case(w))?;
            let e = t.elapsed().as_secs_f32();
            (e < 1.0).then_some((i, e))
        });
        if let Some((i, e)) = flash {
            if e < 0.15 {
                let row = i as f32 * panel::ROW_H;
                if row < p.scroll || row > p.scroll + 200.0 {
                    p.scroll = (row - 60.0).max(0.0);
                }
            }
        }
        let notice = p.notice.as_ref().map(|(n, _)| n.as_str());
        let v = PanelView {
            tab: p.tab,
            enabled: self.state.enabled,
            words: &p.rows,
            blocked: &p.blocked,
            draft: &p.draft,
            caret: p.caret,
            focused: p.focused && p.tab == Tab::Words,
            scroll: p.scroll,
            themes: &cards,
            current_theme: current,
            text_size: self.cfg.text_size_index(),
            effects: self.cfg.window_animations,
            toggles: &toggles,
            hover: p.hover,
            time: p.opened.elapsed().as_secs_f32(),
            flash_row: flash,
            notice,
            shortcuts: &shortcuts,
        };
        let mut cache = std::mem::take(&mut p.cache);
        let frame = panel::render_cached(&self.theme, &self.fonts, p.scale, &v, &mut cache);
        drop(v);
        p.cache = cache;
        let Some(frame) = frame else { return };
        let (w, h) = (frame.pixmap.width(), frame.pixmap.height());
        p.win.update_layered_rgba(p.pos.0, p.pos.1, w, h, frame.pixmap.data());
        p.frame = Some(frame);
    }

    fn clamp_scroll(&mut self) {
        let p = &mut self.panel;
        let Some(f) = &p.frame else { return };
        let Some(list) = f.list else { return };
        let max = ((f.list_content - list.h) / p.scale).max(0.0);
        p.scroll = p.scroll.clamp(0.0, max);
    }

    pub(super) fn on_panel(&mut self, ev: Event) -> bool {
        match ev {
            Event::MouseMove { x, y } => {
                if !self.panel.tracking {
                    self.panel.win.track_leave();
                    self.panel.tracking = true;
                }
                let h = self.panel.frame.as_ref().and_then(|f| f.hit(x as f32, y as f32));
                window::set_text_cursor(h == Some(PanelHit::Input));
                if h != self.panel.hover {
                    self.panel.hover = h;
                    self.paint_panel();
                }
            }
            Event::MouseLeave => {
                self.panel.tracking = false;
                if self.panel.hover.take().is_some() {
                    self.paint_panel();
                }
            }
            Event::LeftDown { x, y } => {
                let h = self.panel.frame.as_ref().and_then(|f| f.hit(x as f32, y as f32));
                match h {
                    Some(PanelHit::Drag) => self.main.post(super::MSG_MOVE_PANEL, 0, 0),
                    Some(PanelHit::Input) => {
                        self.panel.focused = true;
                        self.panel.caret = self.caret_at(x as f32);
                        self.paint_panel();
                    }
                    other => {
                        if other != Some(PanelHit::List) && self.panel.focused && other != Some(PanelHit::Add) {
                            self.panel.focused = false;
                        }
                        self.panel.pressed = other;
                        self.paint_panel();
                    }
                }
            }
            Event::LeftUp { x, y } => {
                let h = self.panel.frame.as_ref().and_then(|f| f.hit(x as f32, y as f32));
                if h.is_some() && h == self.panel.pressed.take() {
                    if let Some(h) = h {
                        self.panel_action(h);
                    }
                }
            }
            Event::Wheel { delta, x, y } => {
                let _ = (x, y);
                if self.panel.tab == Tab::Words {
                    self.panel.scroll -= delta as f32 / 120.0 * panel::ROW_H * 1.5;
                    self.clamp_scroll();
                    self.paint_panel();
                }
            }
            Event::Char(c) => {
                if !(self.panel.focused && self.panel.tab == Tab::Words) {
                    return true;
                }
                match c {
                    0x08 => self.panel.delete(false),
                    0x0D => self.add_draft(),
                    0x1B => self.panel.focused = false,
                    0x16 => {
                        if let Some(t) = sys::clipboard_text() {
                            let first = t.lines().next().unwrap_or("").trim().to_string();
                            self.panel.insert(&first);
                        }
                    }
                    c if c >= 0x20 => {
                        if let Some(ch) = char::from_u32(c) {
                            self.panel.insert(&ch.to_string());
                        }
                    }
                    _ => {}
                }
                self.paint_panel();
            }
            Event::KeyDown { vk: code } => {
                let p = &mut self.panel;
                let editing = p.focused && p.tab == Tab::Words;
                let n = p.draft.chars().count();
                match code {
                    vk::LEFT if editing => p.caret = p.caret.saturating_sub(1),
                    vk::RIGHT if editing => p.caret = (p.caret + 1).min(n),
                    vk::HOME if editing => p.caret = 0,
                    vk::END if editing => p.caret = n,
                    vk::DELETE if editing => p.delete(true),
                    vk::ESCAPE if !editing => {
                        self.panel.hide();
                        self.fg_ours = false;
                        return true;
                    }
                    _ => return false,
                }
                self.paint_panel();
            }
            Event::Activate(on) => {
                self.fg_ours = on;
                if on {
                    self.reset_word();
                } else {
                    self.panel.hover = None;
                }
                if self.panel.visible {
                    self.paint_panel();
                }
            }
            _ => return false,
        }
        true
    }

    fn caret_at(&self, x: f32) -> usize {
        let p = &self.panel;
        let Some(input) = p.frame.as_ref().and_then(|f| f.hits.iter().find(|(_, h)| *h == PanelHit::Input).map(|(r, _)| *r)) else {
            return p.draft.chars().count();
        };
        let left = input.x + 14.0 * p.scale;
        let px = 18.0 * p.scale;
        let chars: Vec<char> = p.draft.chars().collect();
        let mut best = chars.len();
        for i in 0..=chars.len() {
            let w = ui::draw::measure(&self.fonts.ui, px, &chars[..i].iter().collect::<String>());
            if left + w >= x {
                best = if i > 0 {
                    let prev = ui::draw::measure(&self.fonts.ui, px, &chars[..i - 1].iter().collect::<String>());
                    if x - (left + prev) < (left + w) - x {
                        i - 1
                    } else {
                        i
                    }
                } else {
                    0
                };
                break;
            }
        }
        best
    }

    fn add_draft(&mut self) {
        let w = self.panel.draft.trim().to_string();
        if w.is_empty() {
            return;
        }
        if w.contains(char::is_whitespace) {
            self.panel.notice("One word at a time, please (no spaces)");
            return;
        }
        if self.engine.user().is_added(&w) {
            self.panel.notice(&format!("\u{201c}{w}\u{201d} is already in your words"));
            self.panel.flash = Some((w.to_ascii_lowercase(), Instant::now()));
            return;
        }
        if self.add_current_word(Some(w.clone())) {
            self.panel.draft.clear();
            self.panel.caret = 0;
            self.refresh_rows();
        } else {
            self.panel.notice("Only letters and apostrophes can go in a word");
        }
    }

    fn panel_action(&mut self, h: PanelHit) {
        match h {
            PanelHit::Close => {
                self.panel.hide();
                self.fg_ours = false;
                return;
            }
            PanelHit::Minimize => {
                self.panel.win.minimize();
                return;
            }
            PanelHit::Tab(t) => {
                self.panel.tab = t;
                self.panel.focused = t == Tab::Words;
            }
            PanelHit::Enabled => self.set_enabled(!self.state.enabled),
            PanelHit::Add => self.add_draft(),
            PanelHit::Import => self.main.post(super::MSG_IMPORT, 0, 0),
            PanelHit::Export => self.main.post(super::MSG_EXPORT, 0, 0),
            PanelHit::Remove(i) => {
                if let Some(row) = self.panel.rows.get(i).cloned() {
                    if self.engine.remove_word(&row.word) {
                        self.user_dirty = true;
                        self.save_words();
                        self.panel.notice(&format!("Removed \u{201c}{}\u{201d}", row.word));
                    }
                    self.refresh_rows();
                    self.clamp_scroll();
                }
            }
            PanelHit::Unblock(i) => {
                if let Some(w) = self.panel.blocked.get(i).cloned() {
                    self.engine.unblock(&w);
                    self.user_dirty = true;
                    self.save_words();
                    self.panel.notice(&format!("\u{201c}{w}\u{201d} can be suggested again"));
                    self.refresh_rows();
                }
            }
            PanelHit::Theme(i) => {
                if let Some((id, _)) = self.panel.themes.get(i).cloned() {
                    self.choose_theme(&id);
                }
            }
            PanelHit::Size(i) => {
                let v = ["\"S\"", "\"M\"", "\"L\""][i.min(2)];
                self.set_config("text_size", v);
            }
            PanelHit::Effects => {
                let on = !self.cfg.window_animations;
                self.set_config("window_animations", if on { "true" } else { "false" });
            }
            PanelHit::Toggle(i) => self.flip_toggle(i),
            PanelHit::Drag | PanelHit::Input | PanelHit::List => {}
        }
        self.paint_panel();
    }

    fn flip_toggle(&mut self, i: usize) {
        let b = |v: bool| if v { "true" } else { "false" };
        match i {
            0 => {
                let on = !sys::autostart_enabled(APP_NAME);
                if !sys::set_autostart(APP_NAME, on) {
                    self.panel.notice("Couldn't change the startup setting");
                }
                self.panel.autostart = sys::autostart_enabled(APP_NAME);
            }
            1 => {
                let v = !self.cfg.suggest_inside_words;
                self.set_config("suggest_inside_words", b(v));
            }
            2 => {
                let v = !self.cfg.seasonal_themes;
                self.set_config("seasonal_themes", b(v));
                let id = super::effective_theme(&self.cfg, &self.state, &self.paths);
                if id != self.theme_id {
                    self.theme_id = id;
                    self.mtime_theme = mtime(&self.paths.theme(&self.theme_id));
                    self.reload_theme();
                }
            }
            3 => {
                let v = !self.cfg.learn_from_typing;
                self.set_config("learn_from_typing", b(v));
            }
            4 => {
                let v = !self.cfg.pause_in_fullscreen;
                self.set_config("pause_in_fullscreen", b(v));
            }
            5 => {
                let v = !self.cfg.append_space;
                self.set_config("append_space", b(v));
            }
            _ => {}
        }
    }
}
