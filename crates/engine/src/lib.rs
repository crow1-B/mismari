//! Word suggestion engine. No OS dependencies.
//!
//! * Prefix completion and typo-tolerant matching in one trie walk.
//! * Ranking: word frequency, minus a penalty per edit, plus a boost for words
//!   you use.
//! * A personal word list (picked/typed counts and blocked words) that
//!   serialises to a small TSV file.

mod fuzzy;
mod trie;
mod user;

use std::collections::HashMap;

pub use user::UserWords;

/// Score lost per edit, in natural-log units (5.0 ≈ 150× less frequent).
/// Short inputs pay more per edit: one edit in "car" changes a third of it.
fn edit_penalty(input_len: usize) -> f64 {
    4.0 + 8.0 / input_len.max(1) as f64
}
/// Score gained per natural-log unit of personal use.
const USER_BOOST: f64 = 2.0;
/// Bonus when the typed text already is (a misspelling of) the whole word,
/// so "recieve" ranks "receive" above the more frequent "received".
const WHOLE_WORD_BONUS: f64 = 2.0;
/// Slurs: never offered as a completion, only when typed out in full.
const HIDDEN: &[&str] = &[
    "nigger", "niggers", "nigga", "niggas", "faggot", "faggots", "fags", "kike", "kikes", "spic", "spics", "wetback", "wetbacks", "gook",
    "gooks", "darkie", "darkies", "chink", "chinks", "dyke", "dykes", "coon", "coons",
];
/// Inputs longer than this get no suggestions.
const MAX_INPUT: usize = 32;

pub struct Engine {
    words: Vec<Box<str>>,
    freq: Vec<u64>,
    index: HashMap<Box<str>, u32>,
    trie: trie::Trie,
    user: UserWords,
}

#[derive(Debug, Clone, PartialEq)]
struct Candidate {
    word: String,
    dist: u8,
    score: f64,
}

impl Engine {
    /// Builds the engine from "word count" lines (SymSpell frequency format).
    /// Words are lowercased; anything outside `a-z'` is skipped, as are single
    /// letters other than "a" and "i".
    pub fn from_frequency_list(text: &str) -> Engine {
        let mut map: HashMap<String, u64> = HashMap::new();
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            let (Some(w), Some(c)) = (parts.next(), parts.next()) else { continue };
            let Ok(c) = c.parse::<u64>() else { continue };
            let w = w.to_ascii_lowercase();
            if !is_word(&w) || (w.len() == 1 && w != "a" && w != "i") {
                continue;
            }
            *map.entry(w).or_insert(0) += c;
        }
        let mut entries: Vec<(String, u64)> = map.into_iter().collect();
        entries.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let words: Vec<Box<str>> = entries.iter().map(|(w, _)| w.clone().into_boxed_str()).collect();
        let freq: Vec<u64> = entries.iter().map(|(_, c)| *c).collect();
        let index = words.iter().enumerate().map(|(i, w)| (w.clone(), i as u32)).collect();
        let trie = trie::Trie::build(&words, &freq);
        Engine { words, freq, index, trie, user: UserWords::default() }
    }

    pub fn word_count(&self) -> usize {
        self.words.len()
    }

    pub fn contains(&self, word: &str) -> bool {
        self.index.contains_key(word.to_ascii_lowercase().as_str())
    }

    pub fn user(&self) -> &UserWords {
        &self.user
    }

    pub fn set_user(&mut self, user: UserWords) {
        self.user = user;
    }

    /// Up to `limit` suggestions for the partial word `input`, best first,
    /// with the input's capitalisation applied.
    pub fn suggest(&self, input: &str, limit: usize) -> Vec<String> {
        let Some(q) = normalize(input) else { return Vec::new() };
        if q.is_empty() || q.len() > MAX_INPUT || limit == 0 {
            return Vec::new();
        }
        let qb = q.as_bytes();
        let k = fuzzy::max_edits(qb.len());
        let penalty = edit_penalty(qb.len());

        // Best distance per dictionary word.
        let mut dist: HashMap<u32, u8> = HashMap::new();
        fuzzy::walk(&self.trie, qb, k, |node, d| {
            for id in self.trie.top_words(node) {
                dist.entry(id).and_modify(|e| *e = (*e).min(d)).or_insert(d);
            }
        });

        let mut cands: Vec<Candidate> = Vec::with_capacity(dist.len() + 8);
        for (id, d) in dist {
            let word = &self.words[id as usize];
            if self.user.is_blocked(word) || (HIDDEN.contains(&&**word) && **word != *q) {
                continue;
            }
            let score =
                (self.freq[id as usize] as f64).ln() - penalty * d as f64 + self.boost(word) + whole_word_bonus(qb, word.as_bytes(), d);
            cands.push(Candidate { word: word.to_string(), dist: d, score });
        }

        // Personal words that are not in the dictionary.
        for (word, count) in self.user.learned() {
            if self.index.contains_key(word) {
                continue;
            }
            if let Some(d) = fuzzy::prefix_distance(qb, word.as_bytes(), k) {
                // Treat a learned word like a mid-frequency dictionary word.
                let score = 16.0 - penalty * d as f64 + USER_BOOST * (1.0 + count as f64).ln() + whole_word_bonus(qb, word.as_bytes(), d);
                cands.push(Candidate { word: word.to_string(), dist: d, score });
            }
        }

        cands.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.dist.cmp(&b.dist)).then(a.word.cmp(&b.word)));
        cands.truncate(limit);
        cands.into_iter().map(|c| apply_case(input, &c.word)).collect()
    }

    fn boost(&self, word: &str) -> f64 {
        let c = self.user.count(word);
        if c > 0 {
            USER_BOOST * (1.0 + c as f64).ln()
        } else {
            0.0
        }
    }

    /// The user picked `word` from the bar.
    pub fn record_pick(&mut self, word: &str) {
        if let Some(w) = normalize(word) {
            self.user.bump(&w);
        }
    }

    /// The user finished typing `word` by hand. Dictionary words get a boost;
    /// unknown words are counted and start being suggested on the second use.
    pub fn record_typed(&mut self, word: &str) {
        if let Some(w) = normalize(word) {
            if w.len() >= 2 {
                self.user.bump(&w);
            }
        }
    }

    /// Never suggest `word` again (until unblocked by editing the word file).
    pub fn block(&mut self, word: &str) {
        if let Some(w) = normalize(word) {
            self.user.block(&w);
        }
    }
}

fn whole_word_bonus(q: &[u8], word: &[u8], prefix_dist: u8) -> f64 {
    if word.len().abs_diff(q.len()) > prefix_dist as usize {
        return 0.0;
    }
    if fuzzy::distance(q, word) == prefix_dist as usize {
        WHOLE_WORD_BONUS
    } else {
        0.0
    }
}

fn is_word(w: &str) -> bool {
    !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase() || b == b'\'')
}

/// Lowercase ASCII with typographic apostrophes folded; `None` if the text
/// contains anything else.
fn normalize(input: &str) -> Option<String> {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            'a'..='z' | '\'' => out.push(ch),
            'A'..='Z' => out.push(ch.to_ascii_lowercase()),
            '\u{2019}' => out.push('\''),
            _ => return None,
        }
    }
    Some(out)
}

/// Copies the capitalisation style of `typed` onto `word`.
pub fn apply_case(typed: &str, word: &str) -> String {
    let letters: Vec<char> = typed.chars().filter(|c| c.is_ascii_alphabetic()).collect();
    let all_caps = letters.len() >= 2 && letters.iter().all(|c| c.is_ascii_uppercase());
    if all_caps {
        return word.to_ascii_uppercase();
    }
    let first_upper = typed.chars().next().is_some_and(|c| c.is_ascii_uppercase());
    let is_pronoun_i = word == "i" || word.starts_with("i'");
    if first_upper || is_pronoun_i {
        let mut chars = word.chars();
        if let Some(f) = chars.next() {
            return f.to_ascii_uppercase().to_string() + chars.as_str();
        }
    }
    word.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    fn engine() -> &'static Engine {
        static E: OnceLock<Engine> = OnceLock::new();
        E.get_or_init(|| Engine::from_frequency_list(include_str!("../../../data/en_freq.txt")))
    }

    fn has(input: &str, n: usize, want: &str) -> bool {
        engine().suggest(input, n).iter().any(|w| w == want)
    }

    #[test]
    fn loads_dictionary() {
        assert!(engine().word_count() > 75_000);
        assert!(engine().contains("receive"));
        assert!(!engine().contains("q"));
    }

    #[test]
    fn plain_prefix() {
        assert_eq!(engine().suggest("th", 3)[0], "the");
        assert!(has("becau", 3, "because"));
    }

    #[test]
    fn misspellings() {
        assert_eq!(engine().suggest("recieve", 3)[0], "receive");
        assert!(has("recie", 9, "receive"));
        assert!(has("nesesary", 3, "necessary"));
        assert!(has("definat", 9, "definitely"));
        assert!(has("seperat", 3, "separate"));
        assert!(has("teh", 3, "the"));
        assert_eq!(engine().suggest("definately", 1)[0], "definitely");
        assert_eq!(engine().suggest("accomodate", 1)[0], "accommodate");
    }

    #[test]
    fn capitalisation() {
        assert_eq!(engine().suggest("Recieve", 1)[0], "Receive");
        assert_eq!(engine().suggest("THE", 1)[0], "THE");
        assert_eq!(apply_case("i", "i'm"), "I'm");
    }

    #[test]
    fn rejects_non_words() {
        assert!(engine().suggest("ab3", 3).is_empty());
        assert!(engine().suggest("", 3).is_empty());
        assert!(engine().suggest("مرحبا", 3).is_empty());
    }

    #[test]
    fn slurs_are_not_completed() {
        for q in ["nigg", "fagg", "chin", "dyk"] {
            let s = engine().suggest(q, 9);
            assert!(s.iter().all(|w| !HIDDEN.contains(&w.as_str())), "{q}: {s:?}");
        }
    }

    #[test]
    fn personal_words() {
        let mut e = Engine::from_frequency_list("form 1000\nfrom 900\nformat 800\n");
        assert_eq!(e.suggest("fo", 1), vec!["form"]);
        for _ in 0..5 {
            e.record_pick("format");
        }
        assert_eq!(e.suggest("fo", 1), vec!["format"]);
        e.block("format");
        assert!(!e.suggest("fo", 3).contains(&"format".to_string()));
        e.record_typed("forgejo");
        assert!(!e.suggest("forg", 3).contains(&"forgejo".to_string()));
        e.record_typed("forgejo");
        assert!(e.suggest("forg", 3).contains(&"forgejo".to_string()));
        let saved = e.user().to_tsv();
        let back = UserWords::from_tsv(&saved);
        assert!(back.is_blocked("format"));
        assert_eq!(back.count("forgejo"), 2);
    }

    #[test]
    fn fast_enough() {
        let e = engine();
        let t = std::time::Instant::now();
        for q in ["a", "re", "rec", "recie", "nesesary", "internationaliz", "definately"] {
            e.suggest(q, 9);
        }
        // 7 lookups; generous bound so debug builds pass too.
        assert!(t.elapsed().as_millis() < 500, "{:?}", t.elapsed());
    }
}
