//! Tracks the word currently being typed, from key presses alone.

use platform_win::vk;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// A letter or apostrophe.
    Char(char),
    Backspace,
    /// Ctrl+Backspace.
    DeleteWord,
    /// Space, Enter, Tab, digits, punctuation: the word is finished.
    Boundary,
    /// Arrows, Home/End, shortcuts: the caret may be somewhere else now.
    Navigate,
    Escape,
    /// Keys that don't change the text (F-keys, media keys...).
    Ignore,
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
        vk::RETURN | vk::TAB | vk::SPACE => Key::Boundary,
        _ => match ch {
            Some(c) if c.is_ascii_alphabetic() || c == '\'' || c == '\u{2019}' => Key::Char(c),
            Some(c) if c.is_control() => Key::Ignore,
            Some(_) => Key::Boundary,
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

#[derive(Debug, Default)]
pub struct WordBuffer {
    text: String,
    /// Increments whenever a new word starts; used to match caret lookups
    /// to the word they were made for.
    session: u64,
}

impl WordBuffer {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn chars(&self) -> usize {
        self.text.chars().count()
    }

    pub fn session(&self) -> u64 {
        self.session
    }

    pub fn reset(&mut self) {
        self.text.clear();
        self.session += 1;
    }

    pub fn apply(&mut self, key: Key) -> Effect {
        match key {
            Key::Char(c) => {
                if self.text.len() < 64 {
                    self.text.push(c);
                }
                Effect::Changed
            }
            Key::Backspace => {
                if self.text.pop().is_some() {
                    Effect::Changed
                } else {
                    Effect::None
                }
            }
            Key::DeleteWord | Key::Navigate => {
                self.reset();
                Effect::Reset
            }
            Key::Boundary => {
                let word = std::mem::take(&mut self.text);
                self.reset();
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
            // Letters use their own VK code; the apostrophe key is VK_OEM_7.
            let code = if c == '\'' { 0xDE } else { c.to_ascii_uppercase() as u16 };
            w.apply(classify(code, false, false, false, Some(c)));
        }
    }

    #[test]
    fn builds_and_edits_a_word() {
        let mut w = WordBuffer::default();
        typed(&mut w, "Recie");
        assert_eq!(w.text(), "Recie");
        assert_eq!(w.apply(classify(vk::BACK, false, false, false, None)), Effect::Changed);
        assert_eq!(w.text(), "Reci");
        assert_eq!(w.apply(classify(vk::SPACE, false, false, false, Some(' '))), Effect::Committed("Reci".into()));
        assert_eq!(w.text(), "");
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
        assert_eq!(w.apply(classify(0x70, false, false, false, None)), Effect::None); // F1
        assert_eq!(w.apply(classify(vk::ESCAPE, false, false, false, Some('\u{1b}'))), Effect::Dismissed);
        assert_eq!(w.text(), "ab");
    }
}
