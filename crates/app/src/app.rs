//! The running app: connects hooks, caret lookups, the engine and the windows.
//!
//! Threading: everything here runs on the main (UI) thread, including the
//! low-level hook callbacks. Caret lookups run on their own thread and post
//! results back. Callbacks reach the app through `with_app`, which refuses
//! re-entrant access instead of panicking.

use std::cell::{Cell, RefCell};
use std::time::SystemTime;

use engine::{Engine, UserWords};
use platform_win::caret::{self, CaretInfo, CaretWorker};
use platform_win::hooks::{self, Action, FocusChange, KeyEvent};
use platform_win::menu::{self, Item};
use platform_win::tray::{self, Tray};
use platform_win::window::{self, Event, TrayMouse, Window};
use platform_win::{inject, keys, sys, vk, Rect};
use ui::{bar, bubble, BarLayout, Fonts, Hit, Theme};

use crate::config::{self, Config, Paths, State};
use crate::log::log;
use crate::word::{self, Effect, WordBuffer};

mod panel_ui;
use panel_ui::PanelUi;

pub const APP_NAME: &str = "Mismari";
pub const MAIN_CLASS: &str = "Mismari.Main";
const BAR_CLASS: &str = "Mismari.Bar";
const BUBBLE_CLASS: &str = "Mismari.Bubble";
const PANEL_CLASS: &str = "Mismari.Window";

const DICTIONARY: &str = include_str!("../../../data/en_freq.txt");
const THEMES: &[(&str, &str)] = &[
    ("christmas", include_str!("../../../themes/christmas.toml")),
    ("arcade", include_str!("../../../themes/arcade.toml")),
    ("fimbulwinter", include_str!("../../../themes/fimbulwinter.toml")),
    ("dark", include_str!("../../../themes/dark.toml")),
    ("light", include_str!("../../../themes/light.toml")),
];

// Messages to the main window (WM_APP + n).
const MSG_REFRESH: u32 = 1;
const MSG_CARET: u32 = 2;
const MSG_PICK: u32 = 3;
const MSG_EXPAND: u32 = 4;
pub const MSG_SHOW_BUBBLE: u32 = 5;
const MSG_IMPORT: u32 = 6;
const MSG_EXPORT: u32 = 7;
const MSG_MOVE_PANEL: u32 = 8;
const MSG_MOUSE_DOWN: u32 = 9;

const TIMER_TICK: usize = 1;
const TIMER_ANIM: usize = 2;
const TIMER_PAINT: usize = 3;
const HOTKEY_TOGGLE: i32 = 1;
const HOTKEY_ADD: i32 = 2;
const HOTKEY_WINDOW: i32 = 3;

const M_ENABLED: u32 = 1;
const M_BUBBLE: u32 = 2;
const M_SETTINGS: u32 = 3;
const M_THEMES: u32 = 4;
const M_WORDS: u32 = 5;
const M_AUTOSTART: u32 = 6;
const M_QUIT: u32 = 7;
const M_OPEN: u32 = 8;
const M_ADD: u32 = 9;
const M_THEME_BASE: u32 = 100;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    /// Set when a key event couldn't be applied (app busy); the word is reset.
    static DESYNC: Cell<bool> = const { Cell::new(false) };
}

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

/// Where the bar goes for the current word.
#[derive(Debug, Clone, Copy)]
enum Anchor {
    None,
    Pending,
    /// `caret: None` means "unknown, use the docked position".
    At {
        caret: Option<Rect>,
        weak: bool,
    },
}

struct Drag {
    start_cursor: (i32, i32),
    start_pos: (i32, i32),
    moved: bool,
}

pub struct App {
    paths: Paths,
    cfg: Config,
    state: State,
    theme: Theme,
    fonts: Fonts,
    engine: Engine,

    main: Window,
    bar: Window,
    bubble: Window,
    panel: PanelUi,
    /// The theme in use: the chosen one, or Christmas in season.
    theme_id: String,
    tray: Tray,
    caret: CaretWorker,

    word: WordBuffer,
    suggestions: Vec<String>,
    /// The typed word, when Mismari doesn't know it and offers to add it.
    add_offer: Option<String>,
    expanded: bool,
    dismissed: bool,
    anchor: Anchor,
    caret_attempts: u32,
    refresh_queued: bool,
    pending_pick: Option<usize>,
    swallowed: Option<u16>,

    bar_shown: bool,
    bar_layout: Option<BarLayout>,
    bar_pos: (i32, i32),
    bar_hover: Option<Hit>,
    bar_pressed: Option<Hit>,
    bar_tracking: bool,

    fg_exe: String,
    fg_ours: bool,
    fg_blocked: bool,
    fg_fullscreen: bool,
    password: bool,
    last_focus: isize,
    last_logged_source: String,

    bubble_pos: (i32, i32),
    bubble_hover: bool,
    bubble_tracking: bool,
    bubble_pixels: Vec<u8>,
    bubble_size: u32,
    drag: Option<Drag>,

    user_dirty: bool,
    last_hook_fix: Option<std::time::Instant>,
    mtime_config: Option<SystemTime>,
    mtime_theme: Option<SystemTime>,
    mtime_words: Option<SystemTime>,
}

fn mtime(p: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

fn load_theme(paths: &Paths, name: &str) -> Result<Theme, String> {
    let text = std::fs::read_to_string(paths.theme(name)).map_err(|e| format!("theme '{name}': {e}"))?;
    Theme::from_toml(&text).map_err(|e| format!("{name}.toml: {e}"))
}

fn effective_theme(cfg: &Config, state: &State, paths: &Paths) -> String {
    let (month, day) = sys::today();
    if cfg.seasonal_themes && config::christmas_season(month, day) && paths.theme("christmas").exists() {
        "christmas".into()
    } else {
        state.theme.clone()
    }
}

fn load_config(paths: &Paths) -> Result<Config, String> {
    let text = std::fs::read_to_string(paths.config()).map_err(|e| e.to_string())?;
    Config::parse(&text).map_err(|e| format!("config.toml: {e}"))
}

pub fn start(paths: Paths) -> Result<(), String> {
    paths.ensure_defaults(THEMES).map_err(|e| format!("can't create {}: {e}", paths.dir.display()))?;
    let cfg = load_config(&paths).unwrap_or_else(|e| {
        log(&e);
        Config::default()
    });
    crate::log::init(paths.log(), cfg.debug_log);
    log("starting");
    let state = config::load_state(&paths.state());
    let theme_id = effective_theme(&cfg, &state, &paths);
    let theme = load_theme(&paths, &theme_id).unwrap_or_else(|e| {
        log(&e);
        Theme::default()
    });
    let fonts = Fonts::for_theme(&theme, &sys::font_dirs())?;
    let mut engine = Engine::from_frequency_list(DICTIONARY);
    engine.set_user(UserWords::from_tsv(&std::fs::read_to_string(paths.words()).unwrap_or_default()));

    let err = |e: windows_core::Error| e.to_string();
    let main = window::create_main(MAIN_CLASS, Box::new(on_main_event)).map_err(err)?;
    let bar = window::create_overlay(BAR_CLASS, Box::new(on_bar_event)).map_err(err)?;
    let bubble = window::create_overlay(BUBBLE_CLASS, Box::new(on_bubble_event)).map_err(err)?;
    let panel_win = window::create_app_window(PANEL_CLASS, "Mismari", Box::new(on_panel_event)).map_err(err)?;
    let caret = CaretWorker::spawn(main.raw(), MSG_CARET);
    let tray = Tray::new(&main);

    let app = App {
        mtime_config: mtime(&paths.config()),
        mtime_theme: mtime(&paths.theme(&theme_id)),
        mtime_words: mtime(&paths.words()),
        paths,
        cfg,
        state,
        theme,
        fonts,
        engine,
        main,
        bar,
        bubble,
        panel: PanelUi::new(panel_win),
        theme_id,
        tray,
        caret,
        word: WordBuffer::default(),
        suggestions: Vec::new(),
        add_offer: None,
        expanded: false,
        dismissed: false,
        anchor: Anchor::None,
        caret_attempts: 0,
        refresh_queued: false,
        pending_pick: None,
        swallowed: None,
        bar_shown: false,
        bar_layout: None,
        bar_pos: (0, 0),
        bar_hover: None,
        bar_pressed: None,
        bar_tracking: false,
        fg_exe: String::new(),
        fg_ours: false,
        fg_blocked: false,
        fg_fullscreen: false,
        password: false,
        last_focus: 0,
        last_logged_source: String::new(),
        bubble_pos: (0, 0),
        bubble_hover: false,
        bubble_tracking: false,
        bubble_pixels: Vec::new(),
        bubble_size: 0,
        drag: None,
        user_dirty: false,
        last_hook_fix: None,
    };
    APP.with(|a| *a.borrow_mut() = Some(app));
    with_app(App::init);

    hooks::install_keyboard(on_key).map_err(|e| format!("keyboard hook: {e}"))?;
    if let Some(h) = with_app(|a| a.main.raw()) {
        hooks::install_mouse(h, MSG_MOUSE_DOWN);
    }
    hooks::install_focus(on_focus);
    log("ready");
    Ok(())
}

/// Tears down after the message loop ends.
pub fn stop() {
    with_app(App::shutdown);
    APP.with(|a| a.borrow_mut().take());
}

// ------------------------------------------------------------ callbacks

fn on_key(ev: &KeyEvent) -> Action {
    with_app(|a| a.on_key(ev)).unwrap_or_else(|| {
        if !ev.ours {
            DESYNC.with(|d| d.set(true));
        }
        Action::Pass
    })
}

fn on_focus(change: FocusChange) {
    with_app(|a| a.on_focus(change));
}

fn on_main_event(ev: Event) -> bool {
    match ev {
        Event::Tray(TrayMouse::Right) => {
            show_menu();
            return true;
        }
        Event::User { id: MSG_IMPORT, .. } => {
            panel_ui::import_words();
            return true;
        }
        Event::User { id: MSG_EXPORT, .. } => {
            panel_ui::export_words();
            return true;
        }
        Event::User { id: MSG_MOVE_PANEL, .. } => {
            panel_ui::move_panel();
            return true;
        }
        _ => {}
    }
    with_app(|a| a.on_main(ev)).unwrap_or(false)
}

fn on_bar_event(ev: Event) -> bool {
    with_app(|a| a.on_bar(ev)).unwrap_or(false)
}

fn on_panel_event(ev: Event) -> bool {
    match ev {
        Event::Close => {
            with_app(|a| {
                a.panel.hide();
                a.fg_ours = false;
            });
            true
        }
        _ => with_app(|a| a.on_panel(ev)).unwrap_or(false),
    }
}

fn on_bubble_event(ev: Event) -> bool {
    if let Event::RightUp { .. } = ev {
        show_menu();
        return true;
    }
    with_app(|a| a.on_bubble(ev)).unwrap_or(false)
}

/// The menu runs a modal loop, so it is shown without holding the app.
fn show_menu() {
    let Some((main, items)) = with_app(|a| {
        a.reset_word();
        (a.main, a.menu_items())
    }) else {
        return;
    };
    if let Some(id) = menu::popup(&main, &items) {
        with_app(|a| a.on_menu(id));
    }
}

// ------------------------------------------------------------ the app

impl App {
    fn init(&mut self) {
        self.update_foreground(sys::foreground());
        self.place_bubble_initially();
        self.render_bubble();
        if self.state.bubble_visible {
            self.bubble.show();
        }
        self.render_tray();
        self.register_hotkey();
        self.main.set_timer(TIMER_TICK, 1000);
    }

    fn shutdown(&mut self) {
        hooks::uninstall_all();
        self.save_words();
        config::save_state(&self.paths.state(), &self.state);
        self.bar.hide();
        self.bubble.hide();
        self.tray.remove();
        log("stopped");
    }

    fn active(&self) -> bool {
        self.state.enabled && !self.fg_ours && !self.panel.in_front() && !self.fg_blocked && !(self.cfg.pause_in_fullscreen && self.fg_fullscreen) && !self.password
    }

    // ---------------------------------------------------- typing

    fn on_key(&mut self, ev: &KeyEvent) -> Action {
        if ev.ours {
            return Action::Pass;
        }
        if DESYNC.with(|d| d.replace(false)) {
            self.reset_word();
        }
        if !ev.down {
            if self.swallowed == Some(ev.vk) {
                self.swallowed = None;
                return Action::Swallow;
            }
            // Alt+number picks happen once Alt is released, so the app never
            // sees Alt held while we type into it.
            if vk::is_alt(ev.vk) {
                if let Some(i) = self.pending_pick.take() {
                    self.main.post(MSG_PICK, i, 0);
                }
            }
            return Action::Pass;
        }
        if !self.active() {
            return Action::Pass;
        }

        let m = keys::mods();
        let alt = ev.alt || m.alt;
        if self.bar_shown && alt && !m.ctrl && !m.win && (vk::KEY_0..=vk::KEY_9).contains(&ev.vk) {
            let digit = (ev.vk - vk::KEY_0) as usize;
            let visible = self.bar_layout.as_ref().map_or(0, |l| l.visible_count());
            if digit == 0 && self.suggestions.len() > 3 {
                inject::mask_key();
                self.swallowed = Some(ev.vk);
                self.main.post(MSG_EXPAND, 0, 0);
                return Action::Swallow;
            }
            if (1..=visible).contains(&digit) {
                inject::mask_key();
                self.swallowed = Some(ev.vk);
                self.pending_pick = Some(digit - 1);
                return Action::Swallow;
            }
        }
        if vk::is_modifier(ev.vk) {
            return Action::Pass;
        }

        let ch = if m.ctrl || alt || m.win { None } else { keys::translate(ev.vk, ev.scan) };
        match self.word.apply(word::classify(ev.vk, m.ctrl, alt, m.win, ch)) {
            Effect::None => {}
            Effect::Changed => self.queue_refresh(),
            Effect::Committed(w) => {
                if self.cfg.learn_from_typing {
                    self.engine.record_typed(&w);
                    self.user_dirty = true;
                }
                self.after_reset();
            }
            Effect::Reset => {
                self.after_reset();
                self.probe_context();
            }
            Effect::Dismissed => {
                self.dismissed = true;
                self.hide_bar();
            }
        }
        Action::Pass
    }

    fn on_mouse_down(&mut self, x: i32, y: i32) {
        if self.bar_shown && self.bar.rect().contains(x, y) {
            return;
        }
        if self.state.bubble_visible && self.bubble.rect().contains(x, y) {
            return;
        }
        if self.panel.contains(x, y) {
            return;
        }
        // A click elsewhere probably moved the caret.
        self.reset_word();
        self.probe_context();
    }

    /// Asks the app for the text around the caret, to offer suggestions for
    /// the word the caret is now in.
    fn probe_context(&mut self) {
        if self.cfg.suggest_inside_words && self.active() {
            self.caret.request_with_text(self.word.session());
        }
    }

    fn on_focus(&mut self, change: FocusChange) {
        match change {
            FocusChange::Foreground(h) => {
                if self.update_foreground(h) {
                    self.last_focus = h;
                    self.password = false;
                    self.reset_word();
                }
            }
            FocusChange::Focus(h) => {
                if h != 0 && h != self.last_focus {
                    self.last_focus = h;
                    self.password = false;
                    self.reset_word();
                }
            }
        }
    }

    /// Returns false for our own windows (which are ignored).
    fn update_foreground(&mut self, hwnd: isize) -> bool {
        let (pid, exe) = sys::window_process(hwnd);
        if pid == sys::current_pid() {
            self.fg_ours = self.panel.is_window(hwnd);
            return false;
        }
        self.fg_ours = false;
        self.fg_blocked = self.cfg.is_blocked(&exe);
        self.fg_fullscreen = sys::fullscreen_busy();
        if exe != self.fg_exe {
            log(&format!("foreground: {exe} (blocked: {})", self.fg_blocked));
        }
        self.fg_exe = exe;
        true
    }

    fn reset_word(&mut self) {
        self.word.reset();
        self.after_reset();
    }

    /// The word ended or the context changed.
    fn after_reset(&mut self) {
        self.anchor = Anchor::None;
        self.caret_attempts = 0;
        self.dismissed = false;
        self.expanded = false;
        self.pending_pick = None;
        self.suggestions.clear();
        self.add_offer = None;
        self.hide_bar();
    }

    fn queue_refresh(&mut self) {
        if !self.refresh_queued {
            self.refresh_queued = true;
            self.main.post(MSG_REFRESH, 0, 0);
        }
    }

    fn refresh(&mut self) {
        self.refresh_queued = false;
        if !self.active() || self.dismissed || self.word.chars() < self.cfg.min_chars {
            self.hide_bar();
            return;
        }
        let word = self.word.word();
        let s = self.engine.suggest(&word, self.cfg.max_suggestions);
        self.add_offer = self.should_offer_add(&word, &s).then(|| word.clone());
        if s.is_empty() && self.add_offer.is_none() {
            self.suggestions.clear();
            self.hide_bar();
            return;
        }
        self.suggestions = s;
        match self.anchor {
            Anchor::None => self.request_caret(),
            Anchor::Pending => {}
            Anchor::At { weak, .. } => {
                if weak && self.caret_attempts < 3 {
                    self.request_caret();
                }
                self.show_bar();
            }
        }
    }

    fn should_offer_add(&self, word: &str, suggestions: &[String]) -> bool {
        if !self.cfg.offer_add || word.chars().count() < 3 || word.starts_with('\'') || self.engine.knows(word) {
            return false;
        }
        let capital = word.chars().next().is_some_and(|c| c.is_ascii_uppercase());
        capital || !suggestions.iter().take(3).any(|s| Engine::is_close(s, word))
    }

    fn request_caret(&mut self) {
        self.caret_attempts += 1;
        if matches!(self.anchor, Anchor::None) {
            self.anchor = Anchor::Pending;
        }
        self.caret.request(self.word.session());
    }

    fn on_caret(&mut self, info: CaretInfo) {
        if info.session != self.word.session() {
            return;
        }
        if info.password {
            if !self.password {
                log("password field: paused until focus moves");
            }
            self.password = true;
            self.reset_word();
            return;
        }
        if let Some((before, after)) = &info.around {
            if self.word.chars() == 0 && self.word.set_context(before, after) {
                self.dismissed = false;
                self.anchor = Anchor::At { caret: info.rect, weak: info.rect.is_none() || info.source == "element" };
                self.queue_refresh();
                return;
            }
        }
        let key = format!("{} in {}", info.source, self.fg_exe);
        if key != self.last_logged_source {
            log(&format!("caret: {key}"));
            self.last_logged_source = key;
        }
        let weak = info.rect.is_none() || info.source == "element";
        // Never replace a found position with "unknown".
        let keep = matches!(self.anchor, Anchor::At { caret: Some(_), .. }) && info.rect.is_none();
        if !keep {
            self.anchor = Anchor::At { caret: info.rect, weak };
        }
        if !self.suggestions.is_empty() && !self.dismissed && self.active() {
            self.show_bar();
        }
    }

    fn pick(&mut self, index: usize) {
        let Some(word) = self.suggestions.get(index).cloned() else { return };
        let (before, after) = (self.word.before_chars(), self.word.after_chars());
        let space = self.cfg.append_space && after == 0;
        let text = if space { format!("{word} ") } else { word.clone() };
        if !inject::replace_word(before, after, &text) {
            log("could not insert suggestion (the app may be running as administrator)");
        }
        self.engine.record_pick(&word);
        self.user_dirty = true;
        self.word.finish(&text);
        self.after_reset();
    }

    /// Adds the typed word (or `word`) to your words.
    fn add_current_word(&mut self, word: Option<String>) -> bool {
        let w = word.unwrap_or_else(|| self.word.word());
        if w.chars().count() < 2 || !self.engine.add_word(&w) {
            return false;
        }
        self.user_dirty = true;
        self.save_words();
        self.panel.word_added(&w);
        log("word added");
        if self.bar_shown {
            self.refresh();
        }
        true
    }

    fn toggle_expand(&mut self) {
        if self.bar_shown && self.suggestions.len() > 3 {
            self.expanded = !self.expanded;
            self.show_bar();
        }
    }

    fn block_suggestion(&mut self, index: usize) {
        if let Some(w) = self.suggestions.get(index).cloned() {
            self.engine.block(&w);
            self.user_dirty = true;
            self.refresh();
        }
    }

    // ---------------------------------------------------- the bar

    fn dock_point(&self) -> (i32, i32) {
        let (x, y) = sys::cursor_pos();
        let wa = sys::work_area(x, y);
        (wa.left + wa.width() / 2, wa.bottom)
    }

    fn show_bar(&mut self) {
        let Anchor::At { caret, .. } = self.anchor else { return };
        if caret.is_none() && !self.cfg.dock_fallback() {
            self.hide_bar();
            return;
        }
        let (cx, top, bottom) = match caret {
            Some(r) => (r.left, r.top, r.bottom),
            None => {
                let (x, y) = self.dock_point();
                (x, y, y)
            }
        };
        let wa = sys::work_area(cx, top);
        let scale = sys::scale_at(cx, top) * self.cfg.text_scale();
        let gap = (self.theme.bar.gap_to_caret * scale).round() as i32;
        let add = self.add_offer.clone();

        let mut l = bar::layout(&self.theme, &self.fonts, scale, &self.suggestions, self.expanded, true, add.as_deref());
        let mut body_top = if caret.is_none() { wa.bottom - l.body.h as i32 - (16.0 * scale) as i32 } else { top - gap - l.body.h as i32 };
        if caret.is_some() && body_top < wa.top {
            // No room above the line: show it below, growing downwards.
            l = bar::layout(&self.theme, &self.fonts, scale, &self.suggestions, self.expanded, false, add.as_deref());
            body_top = (bottom + gap).min(wa.bottom - l.body.h as i32);
        }
        let margin = l.body.x as i32;
        let body_w = l.body.w as i32;
        let body_left = (cx - body_w / 2).clamp(wa.left + 4, (wa.right - body_w - 4).max(wa.left + 4));
        self.bar_pos = (body_left - margin, body_top - margin);
        self.bar_layout = Some(l);
        self.paint_bar();
    }

    fn paint_bar(&mut self) {
        let Some(l) = &self.bar_layout else { return };
        let Some(pm) = bar::render(&self.theme, &self.fonts, l, &self.suggestions, self.bar_hover) else { return };
        let (x, y) = self.bar_pos;
        if self.bar.update_layered(x, y, l.width, l.height, &ui::to_bgra(&pm)) && !self.bar_shown {
            self.bar.show();
            self.bar_shown = true;
        }
    }

    fn hide_bar(&mut self) {
        if self.bar_shown {
            self.bar.hide();
        }
        self.bar_shown = false;
        self.bar_hover = None;
        self.bar_pressed = None;
        self.bar_tracking = false;
    }

    fn on_bar(&mut self, ev: Event) -> bool {
        let hit = |l: &Option<BarLayout>, x: i32, y: i32| l.as_ref().and_then(|l| l.hit(x as f32, y as f32));
        match ev {
            Event::MouseMove { x, y } => {
                if !self.bar_tracking {
                    self.bar.track_leave();
                    self.bar_tracking = true;
                }
                let h = hit(&self.bar_layout, x, y);
                if h != self.bar_hover {
                    self.bar_hover = h;
                    self.paint_bar();
                }
            }
            Event::MouseLeave => {
                self.bar_tracking = false;
                if self.bar_hover.take().is_some() {
                    self.paint_bar();
                }
            }
            Event::LeftDown { x, y } => self.bar_pressed = hit(&self.bar_layout, x, y),
            Event::LeftUp { x, y } => {
                let h = hit(&self.bar_layout, x, y);
                if h.is_some() && h == self.bar_pressed.take() {
                    match h {
                        Some(Hit::Word(i)) => self.pick(i),
                        Some(Hit::Expand) => self.toggle_expand(),
                        Some(Hit::Add) => {
                            let w = self.add_offer.clone();
                            self.add_current_word(w);
                        }
                        None => {}
                    }
                }
            }
            // Right-click a suggestion: never suggest it again.
            Event::RightUp { x, y } => {
                if let Some(Hit::Word(i)) = hit(&self.bar_layout, x, y) {
                    self.block_suggestion(i);
                }
            }
            _ => return false,
        }
        true
    }

    // ---------------------------------------------------- floating icon

    fn place_bubble_initially(&mut self) {
        let (size, _) = bubble::bubble_metrics(&self.theme, 1.0);
        let half = size as i32 / 2;
        if let (Some(x), Some(y)) = (self.state.bubble_x, self.state.bubble_y) {
            if sys::on_screen(x + half, y + half) {
                self.bubble_pos = (x, y);
                return;
            }
        }
        let wa = sys::primary_work_area();
        let scale = sys::scale_at(wa.right - 1, wa.top);
        let (size, _) = bubble::bubble_metrics(&self.theme, scale);
        self.bubble_pos = (wa.right - size as i32 - (24.0 * scale) as i32, wa.top + wa.height() * 3 / 5);
    }

    fn render_bubble(&mut self) {
        let (x, y) = self.bubble_pos;
        let scale = sys::scale_at(x + 8, y + 8);
        let Some(pm) = bubble::render_bubble(&self.theme, &self.fonts, scale, self.state.enabled, self.bubble_hover) else {
            return;
        };
        self.bubble_size = pm.width();
        self.bubble_pixels = ui::to_bgra(&pm);
        self.bubble.update_layered(x, y, self.bubble_size, self.bubble_size, &self.bubble_pixels);
    }

    fn render_tray(&mut self) {
        let px = tray::icon_size();
        if let Some(pm) = bubble::render_icon(&self.theme, &self.fonts, px, self.state.enabled) {
            let tip = if self.state.enabled { "Mismari: suggestions on" } else { "Mismari: suggestions off" };
            self.tray.set(&ui::to_bgra(&pm), px, tip);
        }
    }

    fn on_bubble(&mut self, ev: Event) -> bool {
        match ev {
            Event::LeftDown { .. } => {
                self.drag = Some(Drag { start_cursor: sys::cursor_pos(), start_pos: self.bubble_pos, moved: false });
                self.bubble.capture();
            }
            Event::MouseMove { .. } => {
                if let Some(d) = &mut self.drag {
                    let (cx, cy) = sys::cursor_pos();
                    let (dx, dy) = (cx - d.start_cursor.0, cy - d.start_cursor.1);
                    if !d.moved && dx * dx + dy * dy > 16 {
                        d.moved = true;
                    }
                    if d.moved {
                        self.bubble_pos = (d.start_pos.0 + dx, d.start_pos.1 + dy);
                        let (x, y) = self.bubble_pos;
                        self.bubble.update_layered(x, y, self.bubble_size, self.bubble_size, &self.bubble_pixels);
                    }
                } else {
                    if !self.bubble_tracking {
                        self.bubble.track_leave();
                        self.bubble_tracking = true;
                    }
                    if !self.bubble_hover {
                        self.bubble_hover = true;
                        self.render_bubble();
                    }
                }
            }
            Event::MouseLeave => {
                self.bubble_tracking = false;
                if self.bubble_hover {
                    self.bubble_hover = false;
                    self.render_bubble();
                }
            }
            Event::LeftUp { .. } => {
                let drag = self.drag.take();
                Window::release_capture();
                match drag {
                    Some(d) if d.moved => self.finish_drag(d),
                    Some(_) => self.set_enabled(!self.state.enabled),
                    None => {}
                }
            }
            Event::CaptureLost => {
                if let Some(d) = self.drag.take() {
                    if d.moved {
                        self.finish_drag(d);
                    }
                }
            }
            _ => return false,
        }
        true
    }

    fn finish_drag(&mut self, d: Drag) {
        let (cx, cy) = sys::cursor_pos();
        if sys::taskbar_rects().iter().any(|r| r.contains(cx, cy)) {
            // Dropped on the taskbar: tuck it into the tray.
            self.bubble_pos = d.start_pos;
            self.set_bubble_visible(false);
            return;
        }
        let size = self.bubble_size as i32;
        let wa = sys::work_area(self.bubble_pos.0 + size / 2, self.bubble_pos.1 + size / 2);
        self.bubble_pos.0 = self.bubble_pos.0.clamp(wa.left - size / 4, wa.right - size * 3 / 4);
        self.bubble_pos.1 = self.bubble_pos.1.clamp(wa.top - size / 4, wa.bottom - size * 3 / 4);
        self.state.bubble_x = Some(self.bubble_pos.0);
        self.state.bubble_y = Some(self.bubble_pos.1);
        config::save_state(&self.paths.state(), &self.state);
        self.render_bubble(); // the new monitor may use a different scale
    }

    fn set_enabled(&mut self, on: bool) {
        self.state.enabled = on;
        config::save_state(&self.paths.state(), &self.state);
        self.reset_word();
        self.render_bubble();
        self.render_tray();
        log(if on { "suggestions on" } else { "suggestions off" });
    }

    fn set_bubble_visible(&mut self, visible: bool) {
        self.state.bubble_visible = visible;
        config::save_state(&self.paths.state(), &self.state);
        if visible {
            self.render_bubble();
            self.bubble.show();
        } else {
            self.bubble.hide();
        }
    }

    // ---------------------------------------------------- main window

    fn on_main(&mut self, ev: Event) -> bool {
        match ev {
            Event::User { id: MSG_REFRESH, .. } => self.refresh(),
            Event::User { id: MSG_CARET, lparam, .. } => {
                // SAFETY: MSG_CARET is only posted by the caret worker.
                let info = unsafe { caret::take(lparam) };
                self.on_caret(*info);
            }
            Event::User { id: MSG_PICK, wparam, .. } => self.pick(wparam),
            Event::User { id: MSG_MOUSE_DOWN, lparam, .. } => {
                let (x, y) = hooks::unpack_point(lparam);
                self.on_mouse_down(x, y);
            }
            Event::User { id: MSG_EXPAND, .. } => self.toggle_expand(),
            Event::User { id: MSG_SHOW_BUBBLE, .. } => {
                self.set_bubble_visible(true);
                self.open_panel(None);
            }
            Event::Tray(TrayMouse::Left) => self.set_bubble_visible(!self.state.bubble_visible),
            Event::TaskbarCreated => self.tray.readd(),
            Event::Timer(TIMER_TICK) => self.tick(),
            Event::Hotkey(HOTKEY_TOGGLE) => self.set_enabled(!self.state.enabled),
            Event::Hotkey(HOTKEY_ADD) => {
                if self.word.chars() == 0 || !self.add_current_word(None) {
                    self.open_panel(Some(ui::panel::Tab::Words));
                }
            }
            Event::Hotkey(HOTKEY_WINDOW) => self.open_panel(None),
            Event::Timer(TIMER_ANIM) => self.panel_tick(),
            Event::Timer(TIMER_PAINT) => self.paint_timer(),
            Event::EndSession => {
                self.save_words();
                config::save_state(&self.paths.state(), &self.state);
            }
            _ => return false,
        }
        true
    }

    fn tick(&mut self) {
        if self.user_dirty {
            self.save_words();
        }
        if hooks::seem_dead() && self.last_hook_fix.is_none_or(|t| t.elapsed().as_secs() >= 30) {
            self.last_hook_fix = Some(std::time::Instant::now());
            log("keyboard hook seems to have been dropped by Windows: reinstalling");
            if let Err(e) = hooks::reinstall() {
                log(&format!("reinstall failed: {e}"));
            }
        }
        let fs = sys::fullscreen_busy();
        if fs != self.fg_fullscreen {
            self.fg_fullscreen = fs;
            if !self.active() {
                self.reset_word();
            }
        }
        let m = mtime(&self.paths.config());
        if m != self.mtime_config {
            self.mtime_config = m;
            self.reload_config();
        }
        let id = effective_theme(&self.cfg, &self.state, &self.paths);
        if id != self.theme_id {
            self.theme_id = id;
            self.mtime_theme = None;
        }
        let m = mtime(&self.paths.theme(&self.theme_id));
        if m != self.mtime_theme {
            self.mtime_theme = m;
            self.reload_theme();
        }
        let m = mtime(&self.paths.words());
        if m != self.mtime_words {
            self.mtime_words = m;
            log("word list changed on disk: reloading");
            self.engine.set_user(UserWords::from_tsv(&std::fs::read_to_string(self.paths.words()).unwrap_or_default()));
            self.panel_changed();
        }
    }

    fn save_words(&mut self) {
        if std::fs::write(self.paths.words(), self.engine.user().to_tsv()).is_ok() {
            self.mtime_words = mtime(&self.paths.words());
        }
        self.user_dirty = false;
    }

    fn reload_config(&mut self) {
        match load_config(&self.paths) {
            Ok(c) => {
                self.cfg = c;
                crate::log::set_enabled(self.cfg.debug_log);
                self.fg_blocked = self.cfg.is_blocked(&self.fg_exe);
                self.register_hotkey();
                self.reset_word();
                let id = effective_theme(&self.cfg, &self.state, &self.paths);
                if id != self.theme_id {
                    self.theme_id = id;
                    self.mtime_theme = mtime(&self.paths.theme(&self.theme_id));
                    self.reload_theme();
                }
                self.panel_changed();
                log("settings reloaded");
            }
            Err(e) => log(&e),
        }
    }

    fn reload_theme(&mut self) {
        let theme = match load_theme(&self.paths, &self.theme_id) {
            Ok(t) => t,
            Err(e) => {
                log(&e);
                return;
            }
        };
        match Fonts::for_theme(&theme, &sys::font_dirs()) {
            Ok(f) => self.fonts = f,
            Err(e) => log(&e),
        }
        self.theme = theme;
        self.render_bubble();
        self.render_tray();
        if self.bar_shown {
            self.show_bar();
        }
        self.panel_changed();
        log(&format!("theme: {}", self.theme_id));
    }

    fn register_hotkey(&mut self) {
        let keys = [
            (HOTKEY_TOGGLE, self.cfg.toggle_hotkey.clone()),
            (HOTKEY_ADD, self.cfg.add_word_hotkey.clone()),
            (HOTKEY_WINDOW, self.cfg.window_hotkey.clone()),
        ];
        for (id, text) in keys {
            self.main.unregister_hotkey(id);
            if text.trim().is_empty() {
                continue;
            }
            let parsed = config::parse_hotkey(&text).and_then(|h| vk::vk_from_name(&h.key).map(|code| (h, code)));
            match parsed {
                Some((h, code)) => {
                    if !self.main.register_hotkey(id, h.ctrl, h.alt, h.shift, h.win, code) {
                        log(&format!("shortcut {text} is taken by another app"));
                    }
                }
                None => log(&format!("can't read shortcut '{text}'")),
            }
        }
    }

    // ---------------------------------------------------- menu

    fn menu_items(&self) -> Vec<Item> {
        let themes: Vec<Item> = self
            .paths
            .theme_names()
            .iter()
            .enumerate()
            .map(|(i, n)| Item::check(M_THEME_BASE + i as u32, &self.theme_title(n), *n == self.theme_id))
            .collect();
        vec![
            Item::check(M_ENABLED, &format!("Suggestions on\t{}", self.cfg.toggle_hotkey), self.state.enabled),
            Item::check(M_BUBBLE, "Show floating icon", self.state.bubble_visible),
            Item::Separator,
            Item::action(M_OPEN, &format!("Open Mismari…\t{}", self.cfg.window_hotkey)),
            Item::action(M_ADD, &format!("Add a word…\t{}", self.cfg.add_word_hotkey)),
            Item::Submenu { text: "Theme".into(), items: themes },
            Item::Separator,
            Item::action(M_SETTINGS, "Edit settings file"),
            Item::action(M_THEMES, "Open themes folder"),
            Item::action(M_WORDS, "Open word file"),
            Item::check(M_AUTOSTART, "Start with Windows", sys::autostart_enabled(APP_NAME)),
            Item::Separator,
            Item::action(M_QUIT, "Quit Mismari"),
        ]
    }

    fn on_menu(&mut self, id: u32) {
        match id {
            M_ENABLED => self.set_enabled(!self.state.enabled),
            M_BUBBLE => self.set_bubble_visible(!self.state.bubble_visible),
            M_SETTINGS => sys::open_path(&self.paths.config()),
            M_THEMES => sys::open_path(&self.paths.themes()),
            M_WORDS => {
                self.save_words();
                sys::open_path(&self.paths.words());
            }
            M_OPEN => self.open_panel(None),
            M_ADD => self.open_panel(Some(ui::panel::Tab::Words)),
            M_AUTOSTART => {
                let on = !sys::autostart_enabled(APP_NAME);
                if !sys::set_autostart(APP_NAME, on) {
                    log("couldn't change startup setting");
                }
            }
            M_QUIT => window::quit(),
            id if id >= M_THEME_BASE => {
                if let Some(name) = self.paths.theme_names().get((id - M_THEME_BASE) as usize).cloned() {
                    self.choose_theme(&name);
                }
            }
            _ => {}
        }
    }
}

impl App {
    /// The user picked a theme. Picking another theme during the Christmas
    /// season turns the seasonal switch off, so the choice sticks.
    fn choose_theme(&mut self, name: &str) {
        self.state.theme = name.to_string();
        config::save_state(&self.paths.state(), &self.state);
        let (month, day) = sys::today();
        if name != "christmas" && self.cfg.seasonal_themes && config::christmas_season(month, day) {
            self.set_config("seasonal_themes", "false");
            self.panel.notice("Seasonal themes turned off");
        }
        self.theme_id = effective_theme(&self.cfg, &self.state, &self.paths);
        self.mtime_theme = mtime(&self.paths.theme(&self.theme_id));
        self.reload_theme();
    }

    fn theme_title(&self, id: &str) -> String {
        load_theme(&self.paths, id).map(|t| t.name).unwrap_or_else(|_| title_case(id))
    }

    /// Changes one setting in config.toml (keeping the user's comments) and
    /// applies it straight away.
    fn set_config(&mut self, key: &str, value: &str) {
        let path = self.paths.config();
        let text = std::fs::read_to_string(&path).unwrap_or_else(|_| config::DEFAULT_CONFIG.to_string());
        let new = config::set_value(&text, key, value);
        if std::fs::write(&path, &new).is_err() {
            log("couldn't save settings");
            return;
        }
        self.mtime_config = mtime(&path);
        if let Ok(c) = Config::parse(&new) {
            self.cfg = c;
        }
    }
}

fn title_case(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}
