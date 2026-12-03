//! Typo-tolerant prefix matching.
//!
//! Distance is optimal string alignment (Levenshtein + adjacent transposition),
//! measured between the typed text and a *prefix* of each word, so "recie"
//! already matches "recei|ve" while the word is still being typed.

use crate::trie::Trie;

/// Max edits allowed for an input of `len` bytes.
pub fn max_edits(len: usize) -> u8 {
    match len {
        0..=2 => 0,
        3..=5 => 1,
        _ => 2,
    }
}

/// Walks the trie and calls `on_match(node, distance)` for every node whose
/// path is within `k` edits of `q`.
pub fn walk(trie: &Trie, q: &[u8], k: u8, mut on_match: impl FnMut(u32, u8)) {
    let n = q.len();
    let first: Vec<u8> = (0..=n as u8).collect();
    let mut rows: Vec<Vec<u8>> = Vec::new();
    for &(b, child) in &trie.nodes[0].children {
        step(trie, q, k, child, b, 0, &first, None, 1, &mut rows, &mut on_match);
    }
}

#[allow(clippy::too_many_arguments)]
fn step(
    trie: &Trie,
    q: &[u8],
    k: u8,
    node: u32,
    c: u8,
    prev_c: u8,
    prev: &[u8],
    prev_prev: Option<&[u8]>,
    depth: usize,
    rows: &mut Vec<Vec<u8>>,
    on_match: &mut impl FnMut(u32, u8),
) {
    let n = q.len();
    let mut row = rows.pop().unwrap_or_default();
    row.clear();
    row.push(depth.min(255) as u8);
    let mut best = row[0];
    for j in 1..=n {
        let cost = u8::from(q[j - 1] != c);
        let mut v = (prev[j] + 1).min(row[j - 1] + 1).min(prev[j - 1] + cost);
        if let Some(pp) = prev_prev {
            if j > 1 && q[j - 1] == prev_c && q[j - 2] == c {
                v = v.min(pp[j - 2] + 1);
            }
        }
        row.push(v);
        best = best.min(v);
    }
    if row[n] <= k {
        on_match(node, row[n]);
    }
    if best <= k {
        for &(b, child) in &trie.nodes[node as usize].children {
            step(trie, q, k, child, b, c, &row, Some(prev), depth + 1, rows, on_match);
        }
    }
    rows.push(row);
}

/// Prefix distance between `q` and `word` (smallest distance over all prefixes
/// of `word`), or `None` if above `k`. Used for the small personal word list.
pub fn prefix_distance(q: &[u8], word: &[u8], k: u8) -> Option<u8> {
    let n = q.len();
    let mut prev_prev: Vec<u8> = Vec::new();
    let mut prev: Vec<u8> = (0..=n as u8).collect();
    let mut found: Option<u8> = None;
    let mut prev_c = 0u8;
    for (i, &c) in word.iter().enumerate() {
        let mut row = Vec::with_capacity(n + 1);
        row.push((i + 1).min(255) as u8);
        let mut best = row[0];
        for j in 1..=n {
            let cost = u8::from(q[j - 1] != c);
            let mut v = (prev[j] + 1).min(row[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 0 && j > 1 && q[j - 1] == prev_c && q[j - 2] == c {
                v = v.min(prev_prev[j - 2] + 1);
            }
            row.push(v);
            best = best.min(v);
        }
        if row[n] <= k {
            found = Some(found.map_or(row[n], |f| f.min(row[n])));
        }
        if best > k {
            break;
        }
        prev_prev = std::mem::replace(&mut prev, row);
        prev_c = c;
    }
    found
}

/// Full optimal-string-alignment distance between `a` and `b`.
pub fn distance(a: &[u8], b: &[u8]) -> usize {
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=m {
        d[0][j] = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = v;
        }
    }
    d[n][m]
}
