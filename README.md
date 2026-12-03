<div align="center">

# Mismari

**Word suggestions like your phone's keyboard, for every app on Windows.**

Start typing anywhere and a small bar appears above your cursor with the
words you probably mean, including the ones you can't spell.

![Rust](https://img.shields.io/badge/Rust-stable-orange?logo=rust)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?logo=windows)
![Offline](https://img.shields.io/badge/network-none-success)
![Language](https://img.shields.io/badge/language-English-lightgrey)

<img src="docs/preview-dark.png" alt="Mismari suggestion bar, floating icon and tray icon (dark theme)" width="420">

</div>

---

## Why

Phones fix spelling as you type. Windows mostly doesn't: you stop, guess,
and then open a browser to check. Mismari brings the phone experience to the
desktop:

| You type | Mismari offers |
|---|---|
| `recieve` | **receive** · received · relieve |
| `nesesary` | **necessary** |
| `definately` | **definitely** |
| `seperat` | **separate** · separated · separation |
| `teh` | **the** · that · this |
| `accomodate` | **accommodate** · accommodated · accommodates |

It doesn't just complete the start of a word. It finds the word you
*meant*, even when the letters you've typed so far are already wrong.

## Features

- **Works in any app:** Notepad, Word, Chrome, Edge, VS Code, chat apps, and
  anything else that takes text.
- **Phone-style bar:** 3 suggestions with the best one in the middle. It
  expands to a 3×3 grid of 9.
- **Understands misspellings:** swapped, missing, extra and wrong letters.
- **Mouse or keyboard:** click a word, or press `Alt+1`…`Alt+9`.
- **Never steals focus:** your cursor stays exactly where it was.
- **Floating toggle icon:** drag it anywhere, or drop it on the taskbar to
  hide it in the tray.
- **Learns your words:** words you pick rank higher next time, and you can
  block any word with a right-click.
- **Themeable:** colours, sizes, fonts and shadows live in plain TOML files,
  and changes apply when you save.
- **Private:** no network access at all. Password fields, password managers
  and terminals are ignored.
- **Light:** one ~2.6 MB exe, no runtime to install, about 1 ms per lookup.

## Quick start

**Option 1: prebuilt.** Run `dist\mismari.exe`. That's it. The floating icon
appears on the right side of your screen.

**Option 2: build it yourself.** You need Rust stable with the MSVC
toolchain.

```powershell
cargo build --release
.\target\release\mismari.exe
```

> [!TIP]
> To start it with Windows, right-click the floating icon and turn on
> **Start with Windows**.

## Using it

### The suggestion bar

| Action | Result |
|---|---|
| Click a word | Replaces what you typed with that word, plus a space |
| `Alt+1` … `Alt+9` | Same, by number (the small digits on the bar) |
| `Alt+0` or the arrow button | Expand to 9 / collapse to 3 |
| Right-click a word | Never suggest that word again |
| `Esc` | Hide the bar until you start the next word |

When the bar expands, the extra rows grow *away* from your text, so the first
row never moves. If there's no room above the line, the bar flips below it.

### The floating icon and the tray

| Action | Result |
|---|---|
| Click the icon | Turn suggestions on / off (the icon turns grey with a slash) |
| Drag the icon | Move it; the position is remembered |
| Drop it on the taskbar | Hide it in the tray |
| Click the tray icon | Show / hide the floating icon |
| Right-click either one | Menu: theme, settings, your words, Start with Windows, Quit |
| `Ctrl+Alt+S` (anywhere) | Turn suggestions on / off |

## Making it yours

Everything lives in `%APPDATA%\Mismari`. Saved changes apply within a
second; you don't need to restart.

| File | What it's for |
|---|---|
| `config.toml` | Behaviour settings (each one is explained in the file) |
| `themes\*.toml` | How the bar and icon look |
| `user_words.tsv` | Words you've picked (ranked higher) and words you've blocked (`-1`) |
| `state.toml` | Managed by the app: on/off, current theme, icon position |
| `mismari.log` | Only written when `debug_log = true`; never contains what you type |

<details>
<summary><b>Settings in <code>config.toml</code></b></summary>

| Key | Default | Meaning |
|---|---|---|
| `min_chars` | `1` | Letters typed before the bar appears |
| `max_suggestions` | `9` | Suggestions when expanded (3–9) |
| `append_space` | `true` | Add a space after an inserted word |
| `toggle_hotkey` | `"Ctrl+Alt+S"` | Global on/off shortcut |
| `caret_fallback` | `"dock"` | If the cursor can't be found: `"dock"` (bottom of the screen) or `"hide"` |
| `pause_in_fullscreen` | `true` | Stay quiet during games, videos and presentations |
| `learn_from_typing` | `false` | Also learn words you type yourself (see [Privacy](#privacy)) |
| `blocklist` | terminals, password managers | Apps where the bar never appears (exe names) |
| `debug_log` | `false` | Write a diagnostic log |

</details>

<details>
<summary><b>Making a theme</b></summary>

1. Right-click the icon and choose **Open themes folder**.
2. Copy `dark.toml` to `mine.toml` and change what you like. Any key you
   delete falls back to the default.
3. Pick **Theme → Mine** from the menu. Edits then show up live every time
   you save.

You can change colours (`#RRGGBB` or `#RRGGBBAA`), corner radius, padding,
chip sizes, shadow, the number hints, the icon colours, and the font (any
`.ttf`/`.otf` in `C:\Windows\Fonts`, or a full path).

| Dark | Light |
|---|---|
| <img src="docs/preview-dark.png" width="300"> | <img src="docs/preview-light.png" width="300"> |

</details>

## How it works

```mermaid
flowchart LR
    K[Key press<br/>in any app] --> H[Keyboard hook<br/>tracks the current word]
    H --> E[Engine<br/>prefix + typo search]
    H -. "30 ms later" .-> C[Caret worker<br/>finds where you type]
    E --> B[Bar renderer<br/>pixels from the theme]
    C --> B
    B --> W[Overlay window<br/>above the cursor]
    W -- "click / Alt+n" --> I[SendInput<br/>replaces the word]
```

**1. Following what you type.** A low-level keyboard hook sees every key and
rebuilds the current word from them. Keys become characters through the
app's own keyboard layout (`ToUnicodeEx`, without breaking dead keys). Space,
Enter, punctuation, arrow keys, mouse clicks and focus changes end the word.
The hook only records the key and returns, because Windows silently drops
hooks that are slow. A watchdog reinstalls the hook if Windows drops it
anyway.

**2. Finding your cursor.** A separate thread asks, in order:

| # | Method | Works for |
|---|---|---|
| 1 | Win32 system caret (`GetGUIThreadInfo`) | Classic apps: Notepad, WordPad, most dialogs |
| 2 | UI Automation text pattern | Chrome, Edge, Office, VS Code, modern apps |
| 3 | MSAA caret object | Older apps that only support IAccessible |
| 4 | Focused field's box | Single-line fields that support nothing else |

If all four fail, the bar docks at the bottom of the screen. These calls go
into other processes and can hang when an app hangs, which is why they never
run on the hook thread.

**3. Choosing words.** The ~80,000-word dictionary lives in a trie. One walk
of the trie computes the edit distance (including swapped letters) between
what you typed and the *start* of every word, and stops early on branches
that are already too far off. Results are ranked by:

```
score = ln(frequency) − penalty × edits + boost(words you use) + bonus(whole-word match)
```

Short inputs pay more per edit, because one wrong letter in "car" matters
more than one in "accommodate".

**4. Drawing the bar.** The `ui` crate renders the bar to a plain pixel
buffer with `tiny-skia` and `ab_glyph`. Windows only receives the finished
pixels, in a layered window with per-pixel transparency. The window is
`WS_EX_NOACTIVATE`, so clicking it never takes focus from the app you're
typing in.

**5. Inserting the word.** One `SendInput` batch sends backspaces for what you
typed, then the chosen word. Mismari tags its own keystrokes so its hook
ignores them. `Alt+n` runs only after you release Alt, after a tap of an
unassigned key, so the app's menu bar doesn't open.

## Project layout

```
mismari/
├── crates/
│   ├── engine/        Dictionary trie, typo-tolerant search, ranking, personal words   (pure Rust)
│   ├── ui/            Themes, layout, rendering to pixel buffers                       (pure Rust)
│   ├── platform-win/  Hooks, caret lookup, SendInput, overlay windows, tray, menus     (Win32)
│   └── app/           The mismari binary: word tracking, behaviour, config files
├── data/en_freq.txt   English word list with frequencies (embedded into the exe)
├── themes/            Built-in themes (written to %APPDATA% on first run)
└── docs/              Images for this README
```

Only `platform-win` touches Windows APIs, so the engine, the look and the
typing logic can all be tested on any OS.

### Extending it

| You want to… | Change |
|---|---|
| A new look | Add a theme file. For a new *layout*, edit `ui::bar::layout` and `ui::bar::render` only. |
| Another language | Load another frequency list into `Engine` and widen `engine::normalize`. |
| Read the real word under the cursor | `platform-win/src/caret.rs` already has the UI Automation element; read the word around the caret there. |
| Next-word prediction | Add word-pair counts to `engine`; show them while the current word is empty. |
| Support another OS | Write a new `platform-*` crate. `engine` and `ui` need no changes. |

## Privacy

- **No network access.** The exe doesn't import any networking libraries.
- **Nothing you type is saved**, except words you *pick* from the bar, in
  `user_words.tsv`.
- **`learn_from_typing` is off by default.** Windows can't always tell that a
  box is a password field, so with this setting on, a password could end up
  in your word list.
- **Password fields** that Windows can recognise pause Mismari until focus
  moves. Password managers and terminals are blocked by default.
- **Slurs** are never offered as completions, only when typed out in full.

## Known limits

- **Apps running as administrator:** Windows keeps normal apps out of them,
  so the bar won't appear there.
- **Chrome and Edge** turn on their accessibility support the first time
  they're asked for the cursor position. This costs a little memory.
- **Very old DPI-unaware apps** at more than 100% scaling may get a slightly
  misplaced bar.
- **Clicking inside a word** and then typing: Mismari only knows the letters
  typed since the click, so picking a suggestion replaces just those
  letters.
- **Antivirus** can flag any global keyboard hook as a possible keylogger. If
  it does, build from source.

## Roadmap

- [ ] Arabic language pack
- [ ] Next-word prediction
- [ ] Read the word under the cursor through UI Automation
- [ ] A settings window in place of editing the TOML file
- [ ] Signed release builds

## Development

```powershell
cargo test                                                   # engine, themes, word tracking, config
cargo run -p engine --release --example try -- recieve teh   # try the engine in a terminal
cargo run -p ui --example preview -- themes/dark.toml `
    C:\Windows\Fonts\segoeui.ttf C:\Windows\Fonts\seguisb.ttf preview   # render a theme to PNGs
```

## Credits

The word list (`data/en_freq.txt`) is the
[SymSpell](https://github.com/wolfgarbe/SymSpell) English frequency dictionary
(MIT, © Wolf Garbe), built from Google Books Ngram data and SCOWL.
