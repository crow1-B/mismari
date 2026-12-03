use std::collections::HashMap;

/// Personal word data: how often you used a word, or that it is blocked.
/// Stored as TSV lines `word<TAB>count`, with count `-1` meaning blocked.
#[derive(Default, Clone, Debug)]
pub struct UserWords {
    counts: HashMap<String, i64>,
}

/// Unknown words become suggestions after this many uses.
const LEARN_THRESHOLD: i64 = 2;

impl UserWords {
    pub fn from_tsv(text: &str) -> UserWords {
        let mut counts = HashMap::new();
        for line in text.lines() {
            let mut parts = line.split('\t');
            let (Some(w), Some(c)) = (parts.next(), parts.next()) else { continue };
            let w = w.trim().to_ascii_lowercase();
            if w.is_empty() || !w.bytes().all(|b| b.is_ascii_lowercase() || b == b'\'') {
                continue;
            }
            if let Ok(c) = c.trim().parse::<i64>() {
                counts.insert(w, c);
            }
        }
        UserWords { counts }
    }

    pub fn to_tsv(&self) -> String {
        let mut rows: Vec<(&String, &i64)> = self.counts.iter().collect();
        rows.sort();
        let mut out = String::from("# word\tcount   (count -1 = never suggest)\n");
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
        self.counts.get(word).is_some_and(|c| *c < 0)
    }

    pub(crate) fn bump(&mut self, word: &str) {
        let c = self.counts.entry(word.to_string()).or_insert(0);
        if *c >= 0 {
            *c += 1;
        }
    }

    pub(crate) fn block(&mut self, word: &str) {
        self.counts.insert(word.to_string(), -1);
    }

    /// Words used often enough to be suggested on their own.
    pub(crate) fn learned(&self) -> impl Iterator<Item = (&str, i64)> {
        self.counts.iter().filter(|(_, c)| **c >= LEARN_THRESHOLD).map(|(w, c)| (w.as_str(), *c))
    }
}
