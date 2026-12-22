//! Tracks the word at the caret: from key presses, and from the text around
//! the caret when the app exposes it (clicking into a word, arrow keys).

use platform_win::vk;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// A letter or apostrophe.
    Char(char),
    Backspace,
    /// Ctrl+Backspace.
    DeleteWord,
    /// Space, Enter, Tab, digits, punctuation: the word is finished.
    Boundary(char),
    /// Arrows, Home/End, shortcuts: the caret may be somewhere else now.
    Navigate,
    Escape,
    /// Keys that don't change the text (F-keys, media keys...).
    Ignore,
}

pub fn is_word_char(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '\'' || c == '\u{2019}'
}

/// Maps a key press to what it does to the current word. `ch` is the
/// character the key produces in the active layout, if any.
pub fn classify(code: u16, ctrl: bool, alt: bool, win: bool, ch: Option<char>) -> Key {
    if ctrl && code == vk::BACK {
        return Key::DeleteWord;
    }
    if ctrl || alt || win {
        return Key::Navigate;
    }
    match code {
        vk::BACK => Key::Backspace,
        vk::ESCAPE => Key::Escape,
        vk::LEFT | vk::RIGHT | vk::UP | vk::DOWN | vk::HOME | vk::END | vk::PRIOR | vk::NEXT | vk::DELETE | vk::INSERT => Key::Navigate,
        vk::RETURN => Key::Boundary('\n'),
        vk::TAB => Key::Boundary('\t'),
        vk::SPACE => Key::Boundary(' '),
        _ => match ch {
            Some(c) if is_word_char(c) => Key::Char(c),
            Some(c) if c.is_control() => Key::Ignore,
            Some(c) => Key::Boundary(c),
            None => Key::Ignore,
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    None,
    Changed,
    /// The word was finished by a boundary key.
    Committed(String),
    /// Context changed; forget the word.
    Reset,
    /// Esc: hide suggestions until the next word.
    Dismissed,
}

const LINE_MAX: usize = 400;

#[derive(Debug, Default)]
pub struct WordBuffer {
    /// The part of the word before the caret.
    text: String,
    /// The part of the word after the caret (set when the caret was put
    /// inside a word, empty while typing at the end of one).
    tail: String,
    /// Everything typed since the caret last jumped, so backspacing over a
    /// space brings the previous word back.
    line: String,
    /// Increments whenever the word context changes; used to match caret
    /// lookups to the word they were made for.
    session: u64,
}

impl WordBuffer {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn text(&self) -> &str {
        &self.text
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn tail(&self) -> &str {
        &self.tail
    }

    /// The whole word around the caret.
    pub fn word(&self) -> String {
        format!("{}{}", self.text, self.tail)
    }

    pub fn chars(&self) -> usize {
        self.text.chars().count() + self.tail.chars().count()
    }

    pub fn before_chars(&self) -> usize {
        self.text.chars().count()
    }

    pub fn after_chars(&self) -> usize {
        self.tail.chars().count()
    }

    pub fn session(&self) -> u64 {
        self.session
    }

    /// Forget the word and the typing history (the caret moved).
    pub fn reset(&mut self) {
        self.text.clear();
        self.tail.clear();
        self.line.clear();
        self.session += 1;
    }

    /// Forget the word but keep the history (a suggestion was inserted).
    pub fn finish(&mut self, inserted: &str) {
        self.text.clear();
        self.tail.clear();
        self.push_line(inserted);
        self.session += 1;
    }

    /// Text read from the app around the caret. Returns true if the caret
    /// is in or next to a word.
    pub fn set_context(&mut self, before: &str, after: &str) -> bool {
        let left: String = {
            let mut v: Vec<char> = before.chars().rev().take_while(|c| is_word_char(*c)).collect();
            v.reverse();
            v.into_iter().collect()
        };
        let right: String = after.chars().take_while(|c| is_word_char(*c)).collect();
        if left.is_empty() && right.is_empty() {
            return false;
        }
        if left.chars().count() > 40 || right.chars().count() > 40 {
            return false;
        }
        self.text = left;
        self.tail = right;
        self.line = before.chars().rev().take(LINE_MAX).collect::<Vec<_>>().into_iter().rev().collect();
        true
    }

    fn push_line(&mut self, s: &str) {
        self.line.push_str(s);
        let n = self.line.chars().count();
        if n > LINE_MAX {
            self.line = self.line.chars().skip(n - LINE_MAX).collect();
        }
    }

    pub fn apply(&mut self, key: Key) -> Effect {
        match key {
            Key::Char(c) => {
                if self.text.len() < 64 {
                    self.text.push(c);
                }
                self.push_line(&c.to_string());
                Effect::Changed
            }
            Key::Backspace => {
                let had_line = self.line.pop();
                if self.text.pop().is_some() {
                    return Effect::Changed;
                }
                if !self.tail.is_empty() {
                    // Backspace at the start of a word joins it to the previous one.
                    self.reset();
                    return Effect::Reset;
                }
                match had_line {
                    Some(c) if !is_word_char(c) => {
                        let mut v: Vec<char> = self.line.chars().rev().take_while(|c| is_word_char(*c)).collect();
                        v.reverse();
                        if v.is_empty() || v.len() > 40 {
                            return Effect::None;
                        }
                        self.text = v.into_iter().collect();
                        self.session += 1;
                        Effect::Changed
                    }
                    Some(_) => Effect::None,
                    None => {
                        self.session += 1;
                        Effect::Reset
                    }
                }
            }
            Key::DeleteWord | Key::Navigate => {
                self.reset();
                Effect::Reset
            }
            Key::Boundary(c) => {
                let word = std::mem::take(&mut self.text) + &std::mem::take(&mut self.tail);
                self.push_line(&c.to_string());
                self.session += 1;
                if word.is_empty() {
                    Effect::Reset
                } else {
                    Effect::Committed(word)
                }
            }
            Key::Escape => Effect::Dismissed,
            Key::Ignore => Effect::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(w: &mut WordBuffer, s: &str) {
        for c in s.chars() {
            let code = match c {
                '\'' => 0xDE,
                ' ' => vk::SPACE,
                '.' => 0xBE,
                _ => c.to_ascii_uppercase() as u16,
            };
            w.apply(classify(code, false, false, false, Some(c)));
        }
    }

    fn back(w: &mut WordBuffer) -> Effect {
        w.apply(classify(vk::BACK, false, false, false, None))
    }

    #[test]
    fn builds_and_edits_a_word() {
        let mut w = WordBuffer::default();
        typed(&mut w, "Recie");
        assert_eq!(w.text(), "Recie");
        assert_eq!(back(&mut w), Effect::Changed);
        assert_eq!(w.text(), "Reci");
        assert_eq!(w.apply(classify(vk::SPACE, false, false, false, Some(' '))), Effect::Committed("Reci".into()));
        assert_eq!(w.text(), "");
    }

    #[test]
    fn backspace_brings_the_previous_word_back() {
        let mut w = WordBuffer::default();
        typed(&mut w, "be more specific ");
        assert_eq!(w.text(), "");
        assert_eq!(back(&mut w), Effect::Changed);
        assert_eq!(w.text(), "specific");
        assert_eq!(back(&mut w), Effect::Changed);
        assert_eq!(w.text(), "specifi");
        typed(&mut w, "c, ");
        back(&mut w);
        assert_eq!(w.text(), "");
        assert_eq!(back(&mut w), Effect::Changed);
        assert_eq!(w.text(), "specific");
    }

    #[test]
    fn finish_keeps_history() {
        let mut w = WordBuffer::default();
        typed(&mut w, "the plan ");
        w.finish("specifically ");
        assert_eq!(back(&mut w), Effect::Changed);
        assert_eq!(w.text(), "specifically");
    }

    #[test]
    fn caret_inside_a_word() {
        let mut w = WordBuffer::default();
        assert!(w.set_context("I need the spec", "ific plan"));
        assert_eq!(w.text(), "spec");
        assert_eq!(w.tail(), "ific");
        assert_eq!(w.word(), "specific");
        assert_eq!((w.before_chars(), w.after_chars()), (4, 4));
        assert!(w.set_context("Hello ", "world"));
        assert_eq!((w.text(), w.tail()), ("", "world"));
        assert!(!w.set_context("Hello, ", " world"));
        typed(&mut w, "x");
        assert_eq!(w.text(), "x");
    }

    #[test]
    fn context_changes_reset() {
        let mut w = WordBuffer::default();
        typed(&mut w, "abc");
        let s = w.session();
        assert_eq!(w.apply(classify(vk::LEFT, false, false, false, None)), Effect::Reset);
        assert!(w.session() > s);
        typed(&mut w, "abc");
        assert_eq!(w.apply(classify(b'V' as u16, true, false, false, None)), Effect::Reset);
        typed(&mut w, "abc");
        assert_eq!(w.apply(classify(vk::BACK, true, false, false, None)), Effect::Reset);
        assert_eq!(w.text(), "");
        assert_eq!(back(&mut w), Effect::Reset);
    }

    #[test]
    fn punctuation_and_digits_end_words() {
        let mut w = WordBuffer::default();
        typed(&mut w, "don't");
        assert_eq!(w.text(), "don't");
        assert_eq!(w.apply(classify(b'1' as u16, false, false, false, Some('1'))), Effect::Committed("don't".into()));
        typed(&mut w, "x");
        assert_eq!(w.apply(classify(0xBE, false, false, false, Some('.'))), Effect::Committed("x".into()));
    }

    #[test]
    fn non_text_keys_are_ignored() {
        let mut w = WordBuffer::default();
        typed(&mut w, "ab");
        assert_eq!(w.apply(classify(0x70, false, false, false, None)), Effect::None);
        assert_eq!(w.apply(classify(vk::ESCAPE, false, false, false, Some('\u{1b}'))), Effect::Dismissed);
        assert_eq!(w.text(), "ab");
    }
}
