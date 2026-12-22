use std::collections::{BTreeMap, HashMap};

/// Personal word data.
///
/// TSV lines:
/// * `word<TAB>count`: how often you used a word; `-1` means never suggest it.
/// * `Word<TAB>added`: a word you added yourself. It keeps the capitals you
///   gave it and is always suggested.
#[derive(Default, Clone, Debug)]
pub struct UserWords {
    counts: HashMap<String, i64>,
    added: BTreeMap<String, String>,
}

const LEARN_THRESHOLD: i64 = 2;

pub(crate) fn valid_key(w: &str) -> bool {
    !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase() || b == b'\'')
}

impl UserWords {
    pub fn from_tsv(text: &str) -> UserWords {
        let mut u = UserWords::default();
        for line in text.lines() {
            if line.starts_with('#') {
                continue;
            }
            let mut parts = line.split('\t');
            let (Some(w), Some(c)) = (parts.next(), parts.next()) else { continue };
            let display = w.trim().replace('\u{2019}', "'");
            let key = display.to_ascii_lowercase();
            if !valid_key(&key) {
                continue;
            }
            let c = c.trim();
            if c.eq_ignore_ascii_case("added") {
                u.added.insert(key, display);
            } else if let Ok(n) = c.parse::<i64>() {
                u.counts.insert(key, n);
            }
        }
        u
    }

    pub fn to_tsv(&self) -> String {
        let mut out = String::from("# word\tcount   (count -1 = never suggest, \"added\" = your own word, keeps its capitals)\n");
        for display in self.added.values() {
            out.push_str(display);
            out.push_str("\tadded\n");
        }
        let mut rows: Vec<(&String, &i64)> = self.counts.iter().filter(|(w, _)| !self.added.contains_key(*w)).collect();
        rows.sort();
        for (w, c) in rows {
            out.push_str(w);
            out.push('\t');
            out.push_str(&c.to_string());
            out.push('\n');
        }
        out
    }

    pub fn count(&self, word: &str) -> i64 {
        self.counts.get(word).copied().unwrap_or(0).max(0)
    }

    pub fn is_blocked(&self, word: &str) -> bool {
        !self.added.contains_key(word) && self.counts.get(word).is_some_and(|c| *c < 0)
    }

    pub fn is_added(&self, word: &str) -> bool {
        self.added.contains_key(&word.to_ascii_lowercase())
    }

    /// Words you added, with their capitals, sorted alphabetically.
    pub fn added_words(&self) -> impl Iterator<Item = &str> {
        self.added.values().map(|s| s.as_str())
    }

    /// Words learned from typing (used at least twice), lowercase.
    pub fn learned_words(&self) -> impl Iterator<Item = &str> {
        self.learned().filter(|(w, _)| !self.added.contains_key(*w)).map(|(w, _)| w)
    }

    pub fn blocked_words(&self) -> impl Iterator<Item = &str> {
        self.counts.iter().filter(|(w, c)| **c < 0 && !self.added.contains_key(*w)).map(|(w, _)| w.as_str())
    }

    pub(crate) fn display(&self, key: &str) -> Option<&str> {
        self.added.get(key).map(|s| s.as_str())
    }

    pub(crate) fn bump(&mut self, word: &str) {
        let c = self.counts.entry(word.to_string()).or_insert(0);
        if *c >= 0 {
            *c += 1;
        }
    }

    pub(crate) fn block(&mut self, word: &str) {
        self.added.remove(word);
        self.counts.insert(word.to_string(), -1);
    }

    pub(crate) fn unblock(&mut self, word: &str) {
        if self.counts.get(word).is_some_and(|c| *c < 0) {
            self.counts.remove(word);
        }
    }

    pub(crate) fn add(&mut self, key: String, display: String) {
        if self.counts.get(&key).is_some_and(|c| *c < 0) {
            self.counts.remove(&key);
        }
        self.added.insert(key, display);
    }

    pub(crate) fn remove(&mut self, key: &str) -> bool {
        let a = self.added.remove(key).is_some();
        let b = self.counts.remove(key).is_some();
        a || b
    }

    pub(crate) fn learned(&self) -> impl Iterator<Item = (&str, i64)> {
        self.counts.iter().filter(|(_, c)| **c >= LEARN_THRESHOLD).map(|(w, c)| (w.as_str(), *c))
    }

    pub(crate) fn added_keys(&self) -> impl Iterator<Item = &str> {
        self.added.keys().map(|s| s.as_str())
    }
}
