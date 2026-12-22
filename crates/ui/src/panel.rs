//! The Mismari window: your words, the look, and general settings.
//! Pure rendering: the app passes in what to show and gets back pixels plus
//! the clickable regions.

use ab_glyph::FontArc;
use tiny_skia::{Pixmap, PixmapPaint, Transform};

use crate::draw::{self, RectF};
use crate::fonts::Fonts;
use crate::theme::{Rgba, Theme};
use crate::{forged, icon, pixel};

pub const WIDTH: f32 = 860.0;
pub const HEIGHT: f32 = 600.0;
const M: f32 = 6.0;
const TITLE_H: f32 = 44.0;
const STRIPE_H: f32 = 6.0;
const NAV_W: f32 = 200.0;
pub const ROW_H: f32 = 48.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Words,
    Look,
    General,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelHit {
    Drag,
    Minimize,
    Close,
    Tab(Tab),
    Enabled,
    Input,
    Add,
    Import,
    Export,
    Remove(usize),
    Unblock(usize),
    Theme(usize),
    Size(usize),
    Effects,
    Toggle(usize),
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tag {
    Name,
    Word,
    Learned,
}

#[derive(Debug, Clone)]
pub struct WordRow {
    pub word: String,
    pub tag: Tag,
}

#[derive(Debug, Clone)]
pub struct Toggle {
    pub label: String,
    pub hint: String,
    pub on: bool,
}

pub struct ThemeCard<'a> {
    pub theme: &'a Theme,
}

pub struct PanelView<'a> {
    pub tab: Tab,
    pub enabled: bool,
    pub words: &'a [WordRow],
    pub blocked: &'a [String],
    pub draft: &'a str,
    /// Caret position in `draft`, in characters.
    pub caret: usize,
    pub focused: bool,
    pub scroll: f32,
    pub themes: &'a [ThemeCard<'a>],
    pub current_theme: usize,
    pub text_size: usize,
    pub effects: bool,
    pub toggles: &'a [Toggle],
    pub hover: Option<PanelHit>,
    /// Seconds since the window opened; drives the animations.
    pub time: f32,
    /// A row to flash (a word just added) and seconds since it started.
    pub flash_row: Option<(usize, f32)>,
    pub notice: Option<&'a str>,
    pub shortcuts: &'a str,
}

/// Keeps the parts of the window that don't move between frames, so an
/// animation frame only paints the moving bits on top.
#[derive(Default)]
pub struct PanelCache {
    key: u64,
    base: Option<Pixmap>,
    nav_mask: Option<tiny_skia::Mask>,
    nav: RectF,
    top: f32,
    logo: RectF,
    caret: Option<RectF>,
    hits: Vec<(RectF, PanelHit)>,
    list: Option<RectF>,
    list_content: f32,
    animated: bool,
}

fn view_key(theme: &Theme, scale: f32, v: &PanelView) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    theme.name.hash(&mut h);
    scale.to_bits().hash(&mut h);
    (v.tab as u8).hash(&mut h);
    v.enabled.hash(&mut h);
    for r in v.words {
        r.word.hash(&mut h);
        (r.tag as u8).hash(&mut h);
    }
    v.blocked.hash(&mut h);
    v.draft.hash(&mut h);
    v.caret.hash(&mut h);
    v.focused.hash(&mut h);
    v.scroll.to_bits().hash(&mut h);
    v.themes.len().hash(&mut h);
    for c in v.themes {
        c.theme.name.hash(&mut h);
    }
    v.current_theme.hash(&mut h);
    v.text_size.hash(&mut h);
    v.effects.hash(&mut h);
    for t in v.toggles {
        t.on.hash(&mut h);
        t.label.hash(&mut h);
    }
    format!("{:?}", v.hover).hash(&mut h);
    v.flash_row.map(|(i, f)| (i, (f / 0.2) as u32)).hash(&mut h);
    v.notice.hash(&mut h);
    v.shortcuts.hash(&mut h);
    h.finish()
}

pub struct PanelFrame {
    pub pixmap: Pixmap,
    pub hits: Vec<(RectF, PanelHit)>,
    pub list: Option<RectF>,
    /// Height of everything in the word list, for scrolling.
    pub list_content: f32,
    /// True if something on screen is animated and needs redrawing.
    pub animated: bool,
}

impl PanelFrame {
    pub fn hit(&self, x: f32, y: f32) -> Option<PanelHit> {
        self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, h)| *h)
    }
}

pub fn size(scale: f32) -> (u32, u32) {
    (((WIDTH + 2.0 * M) * scale).round() as u32, ((HEIGHT + 2.0 * M) * scale).round() as u32)
}

struct Ctx<'a> {
    pm: Pixmap,
    s: f32,
    caret: Option<RectF>,
    rad: f32,
    mask: Option<tiny_skia::Mask>,
    t: &'a Theme,
    f: &'a Fonts,
    hits: Vec<(RectF, PanelHit)>,
    hover: Option<PanelHit>,
}

impl Ctx<'_> {
    fn r(&self, x: f32, y: f32, w: f32, h: f32) -> RectF {
        RectF::new((x * self.s).round(), (y * self.s).round(), (w * self.s).round(), (h * self.s).round())
    }
    fn fill(&mut self, r: RectF, c: Rgba) {
        pixel::fill(&mut self.pm, r, c);
    }
    fn hit(&mut self, r: RectF, h: PanelHit) {
        self.hits.push((r, h));
    }
    fn hovered(&self, h: PanelHit) -> bool {
        self.hover == Some(h)
    }
    fn text(&mut self, font: &FontArc, px: f32, s: &str, x: f32, cy: f32, c: Rgba) -> f32 {
        let size = px * self.s;
        let base = draw::centered_baseline(font, size, cy);
        draw::draw_text(&mut self.pm, font, size, s, x, base, c);
        draw::measure(font, size, s)
    }
    fn measure(&self, font: &FontArc, px: f32, s: &str) -> f32 {
        draw::measure(font, px * self.s, s)
    }
    fn frame(&mut self, r: RectF, w: f32, c: Rgba) {
        pixel::inset_frame(&mut self.pm, r, (w * self.s).round().max(1.0), c);
    }
    /// Fill for a control: rounded when the theme asks for it.
    fn bx(&mut self, r: RectF, c: Rgba) {
        if self.rad > 0.0 {
            draw::fill_rrect(&mut self.pm, r, self.rad, c);
        } else {
            pixel::fill(&mut self.pm, r, c);
        }
    }
    fn bframe(&mut self, r: RectF, w: f32, c: Rgba) {
        if self.rad > 0.0 {
            let lw = (w.min(1.5) * self.s).max(1.0);
            draw::stroke_rrect(&mut self.pm, r.inset(lw / 2.0), self.rad, c, lw);
        } else {
            self.frame(r, w, c);
        }
    }
    /// Fill clipped to the window's rounded outline.
    fn mfill(&mut self, r: RectF, c: Rgba) {
        if let Some(m) = &self.mask {
            forged::rect_in(&mut self.pm, r.x, r.y, r.w, r.h, c, Some(m));
        } else {
            pixel::fill(&mut self.pm, r, c);
        }
    }
}

fn wrap(font: &FontArc, px: f32, text: &str, max_w: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let trial = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if draw::measure(font, px, &trial) > max_w && !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_string();
        } else {
            cur = trial;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Draws the window. Without a cache everything is drawn from scratch.
pub fn render(theme: &Theme, fonts: &Fonts, scale: f32, v: &PanelView) -> Option<PanelFrame> {
    render_cached(theme, fonts, scale, v, &mut PanelCache::default())
}

/// Draws the window, reusing the still parts from the last call when only
/// the animation moved.
pub fn render_cached(theme: &Theme, fonts: &Fonts, scale: f32, v: &PanelView, cache: &mut PanelCache) -> Option<PanelFrame> {
    let key = view_key(theme, scale, v);
    if cache.key != key || cache.base.is_none() {
        render_base(theme, fonts, scale, v, cache)?;
        cache.key = key;
    }
    let mut pm = cache.base.as_ref()?.clone();
    let s = scale;
    let w = &theme.window;
    if v.effects {
        let mut cx = Ctx { pm, s, caret: None, rad: 0.0, mask: None, t: theme, f: fonts, hits: Vec::new(), hover: None };
        let nav = cache.nav;
        let m = cache.nav_mask.as_ref();
        match w.effects.as_str() {
            "snow" => snow(&mut cx, nav, v.time, m),
            "stars" => stars(&mut cx, nav, v.time, m),
            "embers" => embers(&mut cx, nav, v.time, m),
            _ => {}
        }
        if w.effects == "snow" {
            lights(&mut cx, cache.top, v.time);
        }
        if ((v.time / 0.8) as i32) % 2 == 1 {
            let l = cache.logo;
            let lift = (2.0 * s).round();
            pixel::fill(&mut cx.pm, RectF::new(l.x, l.y - lift, l.w, l.h + lift), w.title);
            icon::draw(&mut cx.pm, l.x, l.y - lift, l.w, false);
        }
        pm = cx.pm;
    }
    if let Some(c) = cache.caret {
        if ((v.time * 2.0) as i32) % 2 == 0 {
            pixel::fill(&mut pm, c, w.ink);
        }
    }
    Some(PanelFrame { pixmap: pm, hits: cache.hits.clone(), list: cache.list, list_content: cache.list_content, animated: cache.animated })
}

fn render_base(theme: &Theme, fonts: &Fonts, scale: f32, v: &PanelView, cache: &mut PanelCache) -> Option<()> {
    let (pw, ph) = size(scale);
    let mut cx = Ctx { pm: Pixmap::new(pw, ph)?, s: scale, caret: None, rad: theme.window.radius * 0.6 * scale, mask: None, t: theme, f: fonts, hits: Vec::new(), hover: v.hover };
    let w = &theme.window;
    let s = scale;
    let hs = w.heading_scale.clamp(0.5, 3.0);
    let runes = w.stripe == "runes";
    let stripe_h = if runes { 16.0 } else { STRIPE_H };

    let body = cx.r(M, M, WIDTH, HEIGHT);
    if w.radius > 0.0 {
        let wr = w.radius * s;
        let o = (2.0 * s).round();
        draw::fill_rrect(&mut cx.pm, RectF::new(body.x - o, body.y - o, body.w + 2.0 * o, body.h + 2.0 * o), wr + o, w.outline);
        draw::fill_rrect(&mut cx.pm, body, wr, w.body);
        cx.mask = forged::rrect_mask(&cx.pm, body, wr);
    } else {
        pixel::notched_outline(&mut cx.pm, body, (4.0 * s).round(), w.outline);
        cx.fill(body, w.body);
    }

    let title = cx.r(M, M, WIDTH, TITLE_H);
    cx.mfill(title, w.title);
    cx.hit(title, PanelHit::Drag);
    let logo = RectF::new(((M + 12.0) * s).round(), ((M + 8.0) * s).round(), (28.0 * s).round(), (28.0 * s).round());
    icon::draw(&mut cx.pm, logo.x, logo.y, logo.w, false);
    cx.text(&fonts.heading.clone(), 12.0 * hs, "Mismari", (M + 50.0) * s, title.cy(), w.title_text);
    let close = cx.r(M + WIDTH - 40.0, M + 8.0, 32.0, 28.0);
    let mini = cx.r(M + WIDTH - 78.0, M + 8.0, 32.0, 28.0);
    let close_bg = if cx.hovered(PanelHit::Close) { w.danger } else { Rgba(0x1a, 0x1c, 0x2c, 255) };
    cx.bx(close, close_bg);
    let mini_bg = if cx.hovered(PanelHit::Minimize) { Rgba(0, 0, 0, 90) } else { Rgba(0, 0, 0, 50) };
    cx.bx(mini, mini_bg);
    if cx.rad > 0.0 {
        let k = 4.5 * s;
        draw::line(&mut cx.pm, &[(close.cx() - k, close.cy() - k), (close.cx() + k, close.cy() + k)], Rgba(255, 255, 255, 255), 1.8 * s);
        draw::line(&mut cx.pm, &[(close.cx() - k, close.cy() + k), (close.cx() + k, close.cy() - k)], Rgba(255, 255, 255, 255), 1.8 * s);
    } else {
        draw_x(&mut cx, close, Rgba(255, 255, 255, 255));
    }
    let bar = cx.r(0.0, 0.0, 12.0, 2.0);
    cx.fill(RectF::new(mini.cx() - bar.w / 2.0, mini.cy() + 3.0 * s, bar.w, bar.h.max(2.0)), Rgba(255, 255, 255, 255));
    cx.hit(close, PanelHit::Close);
    cx.hit(mini, PanelHit::Minimize);
    let name_w = cx.measure(&fonts.ui, 14.0, &theme.name);
    cx.text(&fonts.ui.clone(), 14.0, &theme.name, mini.x - name_w - 14.0 * s, title.cy(), w.title_text.with_alpha_scaled(0.85));

    let stripe = cx.r(M, M + TITLE_H, WIDTH, stripe_h);
    if runes {
        let b = &theme.bar;
        let line = if b.band_line.3 > 0 { b.band_line } else { Rgba(0xc9, 0xa4, 0x5c, 255) };
        let text = if w.rune_text.trim().is_empty() { &b.rune_text } else { &w.rune_text };
        let st = forged::RuneStyle {
            text,
            px: 9.0 * s,
            color: b.rune_color,
            glow: b.rune_glow,
            accent: b.rune_accent,
            accent_glow: b.rune_accent_glow,
            accent_scale: b.rune_accent_scale,
            once: b.rune_layout == "once",
        };
        forged::rune_band(&mut cx.pm, stripe, w.stripe_color, w.stripe_color2, line, &fonts.runes, &st, s, None);
    } else {
        pixel::stripe(&mut cx.pm, stripe, &w.stripe, w.stripe_color, w.stripe_color2, s);
    }

    let top = M + TITLE_H + stripe_h;
    let nav = cx.r(M, top, NAV_W, HEIGHT - TITLE_H - stripe_h);
    cx.mfill(nav, w.nav);
    let mut animated = v.effects && matches!(w.effects.as_str(), "snow" | "stars" | "embers");
    if v.effects && w.effects == "snow" {
        pixel::rect(&mut cx.pm, nav.x, nav.y + nav.h - 8.0 * s, nav.w, 8.0 * s, Rgba(255, 255, 255, 255));
    }
    let nav_color = w.nav;

    let tabs = [(Tab::Words, "Dictionary"), (Tab::Look, "Look"), (Tab::General, "General")];
    for (i, (tab, label)) in tabs.iter().enumerate() {
        let r = cx.r(M + 12.0, top + 22.0 + i as f32 * 52.0, NAV_W - 24.0, 44.0);
        let on = v.tab == *tab;
        if on {
            if cx.rad > 0.0 {
                draw::fill_rrect(&mut cx.pm, RectF::new(r.x, r.y + 2.0 * s, r.w, r.h + 2.0 * s), cx.rad, Rgba(0, 0, 0, 90));
            } else {
                cx.fill(RectF::new(r.x, r.y + 4.0 * s, r.w, r.h), w.outline);
            }
            cx.bx(r, w.nav_on);
        } else if cx.hovered(PanelHit::Tab(*tab)) {
            cx.bx(r, w.nav_on.with_alpha_scaled(0.15));
        }
        let col = if on { w.nav_text_on } else { w.nav_text };
        cx.text(&fonts.ui.clone(), 18.0, label, r.x + 14.0 * s, r.cy(), col);
        cx.hit(r, PanelHit::Tab(*tab));
    }
    let foot = cx.r(M + 12.0, M + HEIGHT - 16.0 - 62.0, NAV_W - 24.0, 62.0);
    cx.bx(foot, Rgba(0, 0, 0, 56));
    let dot = cx.r(M + 22.0, M + HEIGHT - 16.0 - 62.0 + 14.0, 10.0, 10.0);
    cx.fill(dot.inset(-2.0 * s), w.outline);
    cx.fill(dot, if v.enabled { Rgba(0x3f, 0xe0, 0x7a, 255) } else { Rgba(0x8a, 0x8f, 0xa3, 255) });
    let status = if v.enabled { "Suggestions on" } else { "Suggestions off" };
    cx.text(&fonts.ui.clone(), 14.0, status, dot.x + dot.w + 10.0 * s, dot.cy(), w.nav_text);
    let count = format!("{} words in your list", v.words.iter().filter(|r| r.tag != Tag::Learned).count());
    cx.text(&fonts.ui.clone(), 14.0, &count, foot.x + 10.0 * s, foot.y + 44.0 * s, w.nav_text.with_alpha_scaled(0.8));
    cx.hit(RectF::new(foot.x, foot.y, foot.w, 30.0 * s), PanelHit::Enabled);

    let x0 = M + NAV_W + 28.0;
    let y0 = top + 26.0;
    let cw = WIDTH - NAV_W - 56.0;
    let bottom = M + HEIGHT - 22.0;
    let mut list = None;
    let mut list_content = 0.0;
    match v.tab {
        Tab::Words => {
            let (l, c) = words_tab(&mut cx, v, x0, y0, cw, bottom);
            list = Some(l);
            list_content = c;
            if v.focused || v.flash_row.is_some() {
                animated = true;
            }
        }
        Tab::Look => look_tab(&mut cx, v, x0, y0, cw),
        Tab::General => general_tab(&mut cx, v, x0, y0, cw),
    }
    cache.nav_mask = nav_mask(&cx.pm, nav, nav_color);
    cache.nav = nav;
    cache.top = top;
    cache.logo = logo;
    cache.caret = cx.caret;
    cache.hits = cx.hits;
    cache.list = list;
    cache.list_content = list_content;
    cache.animated = animated;
    cache.base = Some(cx.pm);
    Some(())
}

/// Opaque where the side panel shows its own colour, so falling snow passes
/// behind the buttons on it.
fn nav_mask(pm: &Pixmap, nav: RectF, c: Rgba) -> Option<tiny_skia::Mask> {
    let mut m = tiny_skia::Mask::new(pm.width(), pm.height())?;
    let want = c.sk().premultiply().to_color_u8();
    let (w, data) = (pm.width() as usize, pm.pixels());
    let md = m.data_mut();
    let (x0, y0) = (nav.x.max(0.0) as usize, nav.y.max(0.0) as usize);
    let x1 = ((nav.x + nav.w) as usize).min(w);
    let y1 = ((nav.y + nav.h) as usize).min(pm.height() as usize);
    for y in y0..y1 {
        for x in x0..x1 {
            let p = data[y * w + x];
            let close = |a: u8, b: u8| a.abs_diff(b) <= 3;
            if close(p.red(), want.red()) && close(p.green(), want.green()) && close(p.blue(), want.blue()) {
                md[y * w + x] = 255;
            }
        }
    }
    Some(m)
}

fn draw_x(cx: &mut Ctx, r: RectF, c: Rgba) {
    let u = (2.0 * cx.s).round().max(1.0);
    let n = 5;
    let x0 = (r.cx() - u * n as f32 / 2.0).round();
    let y0 = (r.cy() - u * n as f32 / 2.0).round();
    for i in 0..n {
        let fi = i as f32;
        pixel::rect(&mut cx.pm, x0 + fi * u, y0 + fi * u, u, u, c);
        pixel::rect(&mut cx.pm, x0 + (n as f32 - 1.0 - fi) * u, y0 + fi * u, u, u, c);
    }
}

fn heading(cx: &mut Ctx, text: &str, x: f32, y: f32) {
    let c = cx.t.window.head;
    let f = cx.f.heading.clone();
    let hs = cx.t.window.heading_scale.clamp(0.5, 3.0);
    cx.text(&f, 14.0 * hs, text, x * cx.s, (y + 9.0) * cx.s, c);
}

fn paragraph(cx: &mut Ctx, text: &str, x: f32, y: f32, max_w: f32, px: f32, c: Rgba) -> f32 {
    let f = cx.f.ui.clone();
    let lines = wrap(&f, px * cx.s, text, max_w * cx.s);
    let lh = px * 1.3;
    for (i, line) in lines.iter().enumerate() {
        cx.text(&f, px, line, x * cx.s, (y + lh * i as f32 + lh / 2.0) * cx.s, c);
    }
    lines.len() as f32 * lh
}

fn outlined_button(cx: &mut Ctx, label: &str, x: f32, y: f32, h: PanelHit) -> f32 {
    let w = cx.t.window.clone();
    let tw = cx.measure(&cx.f.ui.clone(), 15.0, label) / cx.s;
    let r = cx.r(x, y, tw + 24.0, 34.0);
    if cx.hovered(h) {
        cx.bx(r, w.ink.with_alpha_scaled(0.1));
    }
    cx.bframe(r, 2.0, w.ink);
    let f = cx.f.ui.clone();
    cx.text(&f, 15.0, label, r.x + 12.0 * cx.s, r.cy(), w.ink);
    cx.hit(r, h);
    tw + 24.0
}

fn words_tab(cx: &mut Ctx, v: &PanelView, x0: f32, y0: f32, cw: f32, bottom: f32) -> (RectF, f32) {
    let w = cx.t.window.clone();
    let s = cx.s;
    let ui = cx.f.ui.clone();
    heading(cx, "Your words", x0, y0);
    let ew = cx.measure(&ui, 15.0, "Export") / s + 24.0;
    let iw = cx.measure(&ui, 15.0, "Import") / s + 24.0;
    outlined_button(cx, "Export", x0 + cw - ew, y0, PanelHit::Export);
    outlined_button(cx, "Import", x0 + cw - ew - 10.0 - iw, y0, PanelHit::Import);
    paragraph(cx, "Names and words Mismari should always know. They keep the capitals you type.", x0, y0 + 24.0, cw - ew - iw - 30.0, 15.0, w.muted);

    let iy = y0 + 70.0;
    let input = cx.r(x0, iy, cw - 120.0, 44.0);
    cx.bx(input, w.card);
    cx.bframe(input, 3.0, if v.focused { w.accent } else { w.ink });
    cx.hit(input, PanelHit::Input);
    let pad = 14.0 * s;
    let inner_w = input.w - 2.0 * pad;
    if v.draft.is_empty() {
        cx.text(&ui, 18.0, "Type a word, e.g. Yggdrasil", input.x + pad, input.cy(), w.muted.with_alpha_scaled(0.8));
        if v.focused {
            cx.caret = Some(RectF::new(input.x + pad, input.y + 10.0 * s, (2.0 * s).round(), input.h - 20.0 * s));
        }
    } else {
        let before: String = v.draft.chars().take(v.caret).collect();
        let caret_x = cx.measure(&ui, 18.0, &before);
        let shift = (caret_x - inner_w + 4.0 * s).max(0.0);
        let mut field = Pixmap::new(inner_w.max(1.0) as u32, input.h.max(1.0) as u32).unwrap();
        let size = 18.0 * s;
        let base = draw::centered_baseline(&ui, size, input.h / 2.0);
        draw::draw_text(&mut field, &ui, size, v.draft, -shift, base, w.ink);
        if v.focused {
            cx.caret = Some(RectF::new((input.x + pad + caret_x - shift).round(), input.y + 10.0 * s, (2.0 * s).round(), input.h - 20.0 * s));
        }
        cx.pm.draw_pixmap((input.x + pad) as i32, input.y as i32, field.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    let add = cx.r(x0 + cw - 108.0, iy, 108.0, 44.0);
    let pressed = cx.hovered(PanelHit::Add);
    let ar = if pressed { RectF::new(add.x, add.y + 2.0 * s, add.w, add.h) } else { add };
    if cx.rad > 0.0 {
        forged::chip(&mut cx.pm, add, cx.rad, w.accent, w.accent_shadow, (2.0 * s).round(), Rgba(0, 0, 0, 90), Rgba(0, 0, 0, 0), s);
        if pressed {
            draw::fill_rrect(&mut cx.pm, add, cx.rad, Rgba(0, 0, 0, 30));
        }
    } else {
        pixel::chip(&mut cx.pm, ar, w.accent, if pressed { 2.0 * s } else { 4.0 * s }, w.accent_shadow);
    }
    let bold = cx.f.ui_bold.clone();
    let tw = cx.measure(&bold, 18.0, "+ Add");
    cx.text(&bold, 18.0, "+ Add", ar.cx() - tw / 2.0, ar.cy(), w.accent_text);
    cx.hit(add, PanelHit::Add);

    if let Some(n) = v.notice {
        cx.text(&ui, 14.0, n, x0 * s, (iy + 58.0) * s, w.head);
    }

    let ly = iy + 72.0;
    let lh = bottom - ly - 44.0;
    let lr = cx.r(x0, ly, cw, lh);
    cx.bx(lr, w.card);
    let fw = (3.0 * s).round();
    let inner = RectF::new(lr.x + fw, lr.y + fw, lr.w - 2.0 * fw, lr.h - 2.0 * fw);
    cx.hit(lr, PanelHit::List);
    let row_h = (ROW_H * s).round();
    let content = v.words.len() as f32 * row_h;
    if v.words.is_empty() {
        cx.text(&ui, 16.0, "No words yet. Type one above and press Enter.", inner.x + 14.0 * s, inner.y + 28.0 * s, w.muted);
    } else if let Some(mut sub) = Pixmap::new(inner.w.max(1.0) as u32, inner.h.max(1.0) as u32) {
        let scroll = (v.scroll * s).round();
        let rounded = cx.rad > 0.0;
        let rad = cx.rad;
        let first = (scroll / row_h).floor().max(0.0) as usize;
        let mut sub_hits = Vec::new();
        for (i, row) in v.words.iter().enumerate().skip(first) {
            let ry = i as f32 * row_h - scroll;
            if ry > inner.h {
                break;
            }
            if let Some((fi, f)) = v.flash_row {
                if fi == i && f < 0.8 {
                    let step = (f / 0.2).floor();
                    let a = 1.0 - step / 4.0;
                    pixel::rect(&mut sub, 0.0, ry, inner.w, row_h, Rgba(0xf2, 0xc1, 0x4e, (200.0 * a) as u8));
                }
            }
            let cy = ry + row_h / 2.0;
            let size = 18.0 * s;
            let base = draw::centered_baseline(&ui, size, cy);
            draw::draw_text(&mut sub, &ui, size, &row.word, 14.0 * s, base, w.ink);
            let rb = RectF::new(inner.w - 14.0 * s - 32.0 * s, cy - 16.0 * s, (32.0 * s).round(), (32.0 * s).round());
            let hov = v.hover == Some(PanelHit::Remove(i));
            if rounded {
                if hov {
                    draw::fill_rrect(&mut sub, rb, rad, w.danger.with_alpha_scaled(0.15));
                }
                draw::stroke_rrect(&mut sub, rb.inset(0.75 * s), rad, w.danger, 1.5 * s);
            } else {
                if hov {
                    pixel::fill(&mut sub, rb, w.danger.with_alpha_scaled(0.15));
                }
                pixel::inset_frame(&mut sub, rb, (2.0 * s).round(), w.danger);
            }
            if rounded {
                let k = 4.0 * s;
                draw::line(&mut sub, &[(rb.cx() - k, rb.cy() - k), (rb.cx() + k, rb.cy() + k)], w.danger, 1.6 * s);
                draw::line(&mut sub, &[(rb.cx() - k, rb.cy() + k), (rb.cx() + k, rb.cy() - k)], w.danger, 1.6 * s);
            } else {
                let u = (2.0 * s).round().max(1.0);
                let x0 = (rb.cx() - u * 2.5).round();
                let y0 = (rb.cy() - u * 2.5).round();
                for k in 0..5 {
                    let fk = k as f32;
                    pixel::rect(&mut sub, x0 + fk * u, y0 + fk * u, u, u, w.danger);
                    pixel::rect(&mut sub, x0 + (4.0 - fk) * u, y0 + fk * u, u, u, w.danger);
                }
            }
            let (label, bg, fg) = match row.tag {
                Tag::Name => ("name", Rgba(0xe2, 0xf3, 0xe8, 255), Rgba(0x14, 0x5c, 0x34, 255)),
                Tag::Word => ("word", Rgba(0xe3, 0xec, 0xfb, 255), Rgba(0x1d, 0x4a, 0xa3, 255)),
                Tag::Learned => ("learned", Rgba(0xfd, 0xf0, 0xd0, 255), Rgba(0x7a, 0x5a, 0x10, 255)),
            };
            let tpx = 13.0 * s;
            let tw = draw::measure(&ui, tpx, label);
            let pill = RectF::new(rb.x - 12.0 * s - tw - 16.0 * s, cy - 11.0 * s, tw + 16.0 * s, 22.0 * s);
            if rounded {
                draw::fill_rrect(&mut sub, pill, rad * 0.7, bg);
            } else {
                pixel::fill(&mut sub, pill, bg);
            }
            let pb = draw::centered_baseline(&ui, tpx, pill.cy());
            draw::draw_text(&mut sub, &ui, tpx, label, pill.x + 8.0 * s, pb, fg);
            if i + 1 < v.words.len() {
                if rounded {
                    pixel::rect(&mut sub, 10.0 * s, ry + row_h - s, inner.w - 20.0 * s, s.max(1.0), w.line);
                } else {
                    pixel::dashed_hline(&mut sub, 0.0, ry + row_h - 2.0 * s, inner.w, w.line, s);
                }
            }
            sub_hits.push((RectF::new(inner.x + rb.x, inner.y + rb.y, rb.w, rb.h), PanelHit::Remove(i)));
        }
        cx.pm.draw_pixmap(inner.x as i32, inner.y as i32, sub.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        for (r, h) in sub_hits {
            let top = r.y.max(inner.y);
            let bot = (r.y + r.h).min(inner.y + inner.h);
            if bot > top {
                cx.hit(RectF::new(r.x, top, r.w, bot - top), h);
            }
        }
        if content > inner.h {
            let track = RectF::new(lr.x + lr.w - fw - 4.0 * s, inner.y, 4.0 * s, inner.h);
            let frac = inner.h / content;
            let th = (track.h * frac).max(20.0 * s);
            let ty = track.y + (track.h - th) * (scroll / (content - inner.h)).clamp(0.0, 1.0);
            pixel::rect(&mut cx.pm, track.x, ty, track.w, th, w.muted.with_alpha_scaled(0.6));
        }
    }
    cx.bframe(lr, 3.0, w.ink);

    let by = bottom - 30.0;
    let px = cx.f.heading.clone();
    let hs = cx.t.window.heading_scale.clamp(0.5, 3.0);
    let lw = cx.text(&px, 9.0 * hs, "NEVER SUGGEST", x0 * s, (by + 15.0) * s, w.danger);
    let mut bx = x0 * s + lw + 14.0 * s;
    let limit = (x0 + cw) * s;
    for (shown, (i, word)) in v.blocked.iter().enumerate().enumerate() {
        let tw = cx.measure(&ui, 15.0, word);
        let r = RectF::new(bx, by * s, tw + 20.0 * s, 30.0 * s);
        if r.x + r.w > limit - 220.0 * s && shown > 0 {
            break;
        }
        let r = RectF::new(r.x.round(), r.y.round(), r.w.round(), r.h.round());
        let hov = v.hover == Some(PanelHit::Unblock(i));
        cx.bx(r, if hov { w.accent.with_alpha_scaled(0.2) } else { w.card });
        cx.bframe(r, 2.0, w.ink);
        cx.text(&ui, 15.0, word, r.x + 10.0 * s, r.cy(), w.ink);
        cx.fill(RectF::new(r.x + 9.0 * s, r.cy(), tw + 2.0 * s, (2.0 * s).round()), w.ink);
        cx.hit(r, PanelHit::Unblock(i));
        bx = r.x + r.w + 8.0 * s;
    }
    let hint = if v.blocked.is_empty() { "Right-click a suggestion to add it here." } else { "Click one to allow it again." };
    if bx + cx.measure(&ui, 15.0, hint) < limit {
        cx.text(&ui, 15.0, hint, bx + 4.0 * s, (by + 15.0) * s, w.muted);
    }
    (inner, content)
}

fn switch(cx: &mut Ctx, x: f32, y: f32, on: bool, h: PanelHit) -> RectF {
    let w = cx.t.window.clone();
    let s = cx.s;
    let r = cx.r(x, y, 64.0, 32.0);
    let k = (24.0 * s).round();
    let kx = if on { r.x + r.w - 4.0 * s - k } else { r.x + 4.0 * s };
    let kr = RectF::new(kx.round(), (r.y + 4.0 * s).round(), k, k);
    if cx.rad > 0.0 {
        draw::fill_rrect(&mut cx.pm, r, r.h / 2.0, if on { w.accent } else { w.line.mix(w.muted, 0.35) });
        if let Some(p) = draw::circle(kr.cx(), kr.cy(), k / 2.0) {
            draw::fill_path(&mut cx.pm, &p, Rgba(255, 255, 255, 255));
        }
    } else {
        cx.fill(r, if on { w.accent } else { w.line.mix(w.muted, 0.35) });
        cx.frame(r, 2.0, w.ink);
        cx.fill(kr.inset(-2.0 * s), w.ink);
        cx.fill(kr, Rgba(255, 255, 255, 255));
    }
    cx.hit(r, h);
    r
}

fn look_tab(cx: &mut Ctx, v: &PanelView, x0: f32, y0: f32, cw: f32) {
    let w = cx.t.window.clone();
    let s = cx.s;
    let ui = cx.f.ui.clone();
    heading(cx, "Look", x0, y0);
    paragraph(cx, "Pick a theme. This window and the bar change with it.", x0, y0 + 24.0, cw, 15.0, w.muted);
    let gy = y0 + 58.0;
    let cols = if v.themes.len() > 4 { 3 } else { 2 };
    let card_w = (cw - 14.0 * (cols as f32 - 1.0)) / cols as f32;
    let card_h = 112.0;
    for (i, card) in v.themes.iter().enumerate() {
        let col = (i % cols) as f32;
        let row = (i / cols) as f32;
        let r = cx.r(x0 + col * (card_w + 14.0), gy + row * (card_h + 14.0), card_w, card_h);
        let t = card.theme;
        let ground = t.window.outer;
        let preview = RectF::new(r.x, r.y, r.w, (76.0 * s).round());
        cx.bx(r, Rgba(255, 255, 255, 255));
        if cx.rad > 0.0 {
            let m = forged::rrect_mask(&cx.pm, r, cx.rad);
            forged::rect_in(&mut cx.pm, preview.x, preview.y, preview.w, preview.h, ground, m.as_ref());
        } else {
            cx.fill(preview, ground);
        }
        let chip_bg = |c: Rgba| if c.3 == 0 { t.bar.background.mix(Rgba(255, 255, 255, 255), 0.08) } else { c };
        let words = ["word", "best", "word"];
        let px = 13.0;
        let cws: Vec<f32> = words.iter().map(|wd| cx.measure(&ui, px, wd) + 16.0 * s).collect();
        let bw = cws.iter().sum::<f32>() + 2.0 * 4.0 * s + 2.0 * 6.0 * s;
        let bh = 36.0 * s;
        let bar = RectF::new((preview.cx() - bw / 2.0).round(), (preview.cy() - bh / 2.0 + 2.0 * s).round(), bw.round(), bh.round());
        if t.is_pixel() {
            pixel::notched_outline(&mut cx.pm, bar, (3.0 * s).round(), t.bar.outline);
        }
        cx.fill(bar, t.bar.background.with_alpha_scaled(1.0));
        let top = if t.bar.stripe_color.3 > 0 { t.bar.stripe_color } else { t.chip.best_text };
        cx.fill(RectF::new(bar.x, bar.y, bar.w, (4.0 * s).round()), top);
        let mut x = bar.x + 6.0 * s;
        for (k, wd) in words.iter().enumerate() {
            let best = k == 1;
            let bg = if best { chip_bg(t.chip.best_background) } else { chip_bg(t.chip.background) };
            let fg = if best { t.chip.best_text } else { t.chip.text };
            let cr = RectF::new(x.round(), (bar.y + 10.0 * s).round(), cws[k].round(), (20.0 * s).round());
            cx.fill(cr, bg);
            let f = if best { cx.f.ui_bold.clone() } else { ui.clone() };
            cx.text(&f, px, wd, cr.x + 8.0 * s, cr.cy(), fg);
            x += cws[k] + 4.0 * s;
        }
        let selected = i == v.current_theme;
        let hov = v.hover == Some(PanelHit::Theme(i));
        cx.text(&ui, 17.0, &t.name, r.x + 12.0 * s, r.y + (76.0 + 18.0) * s, Rgba(0x1a, 0x1c, 0x2c, 255));
        if selected {
            let tw = cx.measure(&ui, 13.0, "In use");
            cx.text(&ui, 13.0, "In use", r.x + r.w - 12.0 * s - tw, r.y + (76.0 + 18.0) * s, w.accent.mix(Rgba(0, 0, 0, 255), 0.25));
        }
        let ring = if selected { 4.0 } else if hov { 3.0 } else { 2.0 };
        cx.bframe(r, ring, if selected { w.accent } else { Rgba(0x1a, 0x1c, 0x2c, 255) });
        cx.hit(r, PanelHit::Theme(i));
    }
    let rows = v.themes.len().div_ceil(cols) as f32;
    let oy = gy + rows * (card_h + 14.0) + 8.0;
    cx.text(&ui, 17.0, "Text size", x0 * s, (oy + 18.0) * s, w.ink);
    for (i, label) in ["S", "M", "L"].iter().enumerate() {
        let r = cx.r(x0 + 170.0 + i as f32 * 50.0, oy, 44.0, 36.0);
        let on = v.text_size == i;
        let hov = v.hover == Some(PanelHit::Size(i));
        cx.bx(r, if on { w.ink } else if hov { w.card.mix(w.ink, 0.1) } else { w.card });
        cx.bframe(r, 2.0, w.ink);
        let tw = cx.measure(&ui, 16.0, label);
        cx.text(&ui, 16.0, label, r.cx() - tw / 2.0, r.cy(), if on { w.body } else { w.ink });
        cx.hit(r, PanelHit::Size(i));
    }
    let ay = oy + 52.0;
    cx.text(&ui, 17.0, "Animations", x0 * s, (ay + 16.0) * s, w.ink);
    switch(cx, x0 + 170.0, ay, v.effects, PanelHit::Effects);
    cx.text(&ui, 14.0, "Snow, lights, stars and embers in this window", (x0 + 250.0) * s, (ay + 16.0) * s, w.muted);
}

fn general_tab(cx: &mut Ctx, v: &PanelView, x0: f32, y0: f32, cw: f32) {
    let w = cx.t.window.clone();
    let s = cx.s;
    let ui = cx.f.ui.clone();
    heading(cx, "General", x0, y0);
    let ly = y0 + 32.0;
    let row_h = 56.0;
    let box_r = cx.r(x0, ly, cw, row_h * v.toggles.len() as f32 + 6.0);
    cx.bx(box_r, w.card);
    for (i, t) in v.toggles.iter().enumerate() {
        let ry = ly + 3.0 + i as f32 * row_h;
        cx.text(&ui, 17.0, &t.label, (x0 + 14.0) * s, (ry + 18.0) * s, w.ink);
        cx.text(&ui, 14.0, &t.hint, (x0 + 14.0) * s, (ry + 38.0) * s, w.muted);
        switch(cx, x0 + cw - 14.0 - 64.0, ry + 12.0, t.on, PanelHit::Toggle(i));
        if i + 1 < v.toggles.len() {
            pixel::dashed_hline(&mut cx.pm, (x0 + 3.0) * s, (ry + row_h - 2.0) * s, (cw - 6.0) * s, w.line, s);
        }
    }
    cx.bframe(box_r, 3.0, w.ink);
    let sy = ly + row_h * v.toggles.len() as f32 + 22.0;
    paragraph(cx, v.shortcuts, x0, sy, cw, 15.0, w.muted);
}

fn snow(cx: &mut Ctx, nav: RectF, t: f32, m: Option<&tiny_skia::Mask>) {
    let s = cx.s;
    for i in 0..16 {
        let fi = i as f32;
        let x = nav.x + (((i * 37) % 188) as f32) * s;
        let size = if i % 3 == 0 { 6.0 } else { 4.0 } * s;
        let dur = 6.0 + (i % 5) as f32 * 1.7;
        let off = (fi * 1.9) % 9.0;
        let p = ((t + off) / dur).fract();
        let y = nav.y - 20.0 * s + p * (nav.h + 20.0 * s);
        let a = if i % 2 == 1 { 230 } else { 150 };
        if y + size < nav.y + nav.h - 8.0 * s {
            forged::rect_in(&mut cx.pm, x.round(), y.max(nav.y).round(), size.round(), size.round(), Rgba(255, 255, 255, a), m);
        }
    }
}

fn stars(cx: &mut Ctx, nav: RectF, t: f32, m: Option<&tiny_skia::Mask>) {
    let s = cx.s;
    let colors = [Rgba(0x3e, 0xe0, 0xd0, 255), Rgba(0xff, 0x5c, 0x8a, 255), Rgba(0xff, 0xf4, 0xe0, 255)];
    for i in 0..12 {
        let fi = i as f32;
        let h = (i as u32).wrapping_mul(2_654_435_761).rotate_left(7) ^ 0x9e37_79b9;
        let x = nav.x + ((h % 170) as f32 + 10.0) * s;
        let y = nav.y + (180.0 + ((h / 170) % 260) as f32) * s;
        let on = (((t / 0.9) + fi * 0.37) as i32) % 2 == 0;
        let c = colors[i % 3].with_alpha_scaled(if on { 1.0 } else { 0.3 });
        let u = (2.0 * s).round().max(1.0);
        forged::rect_in(&mut cx.pm, (x + u).round(), (y - u).round(), u, 3.0 * u, c, m);
        forged::rect_in(&mut cx.pm, x.round(), y.round(), 3.0 * u, u, c, m);
    }
}

fn embers(cx: &mut Ctx, nav: RectF, t: f32, m: Option<&tiny_skia::Mask>) {
    let s = cx.s;
    for i in 0..14 {
        let fi = i as f32;
        let x = nav.x + (((i * 37 + 11) % 180) as f32 + 6.0) * s;
        let size = if i % 4 == 0 { 3.0 } else { 2.0 } * s;
        let dur = 9.0 + (i % 5) as f32 * 2.0;
        let p = ((t + fi * 1.3) / dur).fract();
        let y = nav.y - 10.0 * s + p * (nav.h + 10.0 * s);
        forged::rect_in(&mut cx.pm, x - size / 2.0, y - size / 2.0, size, size, Rgba(0xcf, 0xe9, 0xf5, if i % 2 == 0 { 200 } else { 120 }), m);
    }
    let colors = [Rgba(0xff, 0x7a, 0x2f, 255), Rgba(0xff, 0xb1, 0x4a, 255), Rgba(0xff, 0x5a, 0x1f, 255)];
    for i in 0..10 {
        let fi = i as f32;
        let dur = 5.0 + (i % 4) as f32 * 1.5;
        let p = ((t + fi * 0.9) / dur).fract();
        let x = nav.x + (((i * 53 + 20) % 170) as f32 + 10.0 + p * 24.0) * s;
        let y = nav.y + nav.h - p * nav.h * 0.85;
        let r = if i % 3 == 0 { 2.5 } else { 1.8 } * s;
        let c = colors[i % 3].with_alpha_scaled(1.0 - p);
        forged::rect_in(&mut cx.pm, x - 2.2 * r, y - 2.2 * r, 4.4 * r, 4.4 * r, c.with_alpha_scaled(0.18), m);
        forged::rect_in(&mut cx.pm, x - r, y - r, 2.0 * r, 2.0 * r, c, m);
    }
}

fn lights(cx: &mut Ctx, top: f32, t: f32) {
    let s = cx.s;
    let colors = [Rgba(0xd9, 0x36, 0x3e, 255), Rgba(0xf2, 0xc1, 0x4e, 255), Rgba(0x3f, 0xe0, 0x7a, 255), Rgba(0x4c, 0x9d, 0xff, 255), Rgba(0xff, 0x7a, 0xd9, 255)];
    let n = 22;
    for i in 0..n {
        let fi = i as f32;
        let x = (M + (fi + 0.5) * WIDTH / n as f32) * s;
        let y = top * s;
        pixel::rect(&mut cx.pm, x - s, y, 2.0 * s, 4.0 * s, Rgba(0x1a, 0x1c, 0x2c, 255));
        let on = (((t / 0.6) + fi * 0.31) as i32) % 2 == 0;
        let c = colors[i % 5].with_alpha_scaled(if on { 1.0 } else { 0.3 });
        pixel::rect(&mut cx.pm, x - 3.0 * s, y + 4.0 * s, 6.0 * s, 8.0 * s, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_every_tab_and_finds_controls() {
        let fonts = Fonts::load(&crate::theme::FontSpec { regular: "builtin:pixelify".into(), bold: "builtin:pixelify-bold".into(), size: 19.0 }, &[]).unwrap();
        let theme = Theme::default();
        let cards = [ThemeCard { theme: &theme }];
        let words: Vec<WordRow> = (0..30).map(|i| WordRow { word: format!("w{i}"), tag: Tag::Word }).collect();
        let toggles = vec![Toggle { label: "A".into(), hint: "b".into(), on: true }];
        for tab in [Tab::Words, Tab::Look, Tab::General] {
            for list in [&words[..0], &words[..]] {
                let v = PanelView {
                    tab,
                    enabled: false,
                    words: list,
                    blocked: &[],
                    draft: "",
                    caret: 0,
                    focused: true,
                    scroll: 500.0,
                    themes: &cards,
                    current_theme: 0,
                    text_size: 2,
                    effects: false,
                    toggles: &toggles,
                    hover: None,
                    time: 0.0,
                    flash_row: None,
                    notice: None,
                    shortcuts: "x",
                };
                let f = render(&theme, &fonts, 1.5, &v).unwrap();
                assert_eq!((f.pixmap.width(), f.pixmap.height()), size(1.5));
                assert!(f.hits.iter().any(|(_, h)| *h == PanelHit::Close));
                assert!(f.hits.iter().any(|(_, h)| *h == PanelHit::Tab(Tab::General)));
                if tab == Tab::Words {
                    assert!(f.hits.iter().any(|(_, h)| *h == PanelHit::Input));
                    assert!(f.list.is_some());
                }
            }
        }
    }
}
