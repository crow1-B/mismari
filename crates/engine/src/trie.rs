//! Byte trie over a lexicographically sorted word list.
//!
//! Because the words are sorted, every node owns a contiguous range of word ids,
//! so "all completions under this prefix" is just `start..end`. Nodes with large
//! ranges also keep a precomputed list of their most frequent words so lookups
//! never scan thousands of entries.

/// Most-frequent words remembered per large node.
pub const TOP_PER_NODE: usize = 16;

pub struct Node {
    /// Children sorted by byte.
    pub children: Vec<(u8, u32)>,
    pub start: u32,
    pub end: u32,
    top_off: u32,
    top_len: u8,
}

pub struct Trie {
    pub nodes: Vec<Node>,
    tops: Vec<u32>,
}

impl Trie {
    /// `words` must be sorted and unique; `freq[i]` belongs to `words[i]`.
    pub fn build(words: &[Box<str>], freq: &[u64]) -> Trie {
        let mut nodes = vec![Node { children: Vec::new(), start: 0, end: words.len() as u32, top_off: 0, top_len: 0 }];
        for (id, w) in words.iter().enumerate() {
            let id = id as u32;
            let mut cur = 0usize;
            for &b in w.as_bytes() {
                // Sorted insertion: an existing child for `b` is always the last one.
                let next = match nodes[cur].children.last() {
                    Some(&(cb, child)) if cb == b => child as usize,
                    _ => {
                        let child = nodes.len();
                        nodes.push(Node { children: Vec::new(), start: id, end: id + 1, top_off: 0, top_len: 0 });
                        nodes[cur].children.push((b, child as u32));
                        child
                    }
                };
                nodes[next].end = id + 1;
                cur = next;
            }
        }

        // Children are always created after their parent, so walking backwards
        // visits every child before its parent.
        let mut tops: Vec<u32> = Vec::new();
        let mut scratch: Vec<u32> = Vec::new();
        for i in (0..nodes.len()).rev() {
            let n = &nodes[i];
            if (n.end - n.start) as usize <= TOP_PER_NODE {
                continue;
            }
            scratch.clear();
            // A word that ends exactly at this node sorts first in its range.
            let depth_word = n.start as usize;
            let first_child_start = n.children.first().map(|c| nodes[c.1 as usize].start).unwrap_or(n.end);
            if (depth_word as u32) < first_child_start {
                scratch.push(depth_word as u32);
            }
            for &(_, c) in &n.children {
                let c = &nodes[c as usize];
                if (c.end - c.start) as usize <= TOP_PER_NODE {
                    scratch.extend(c.start..c.end);
                } else {
                    scratch.extend_from_slice(&tops[c.top_off as usize..c.top_off as usize + c.top_len as usize]);
                }
            }
            scratch.sort_unstable_by(|a, b| freq[*b as usize].cmp(&freq[*a as usize]));
            scratch.truncate(TOP_PER_NODE);
            let off = tops.len() as u32;
            tops.extend_from_slice(&scratch);
            let n = &mut nodes[i];
            n.top_off = off;
            n.top_len = scratch.len() as u8;
        }
        Trie { nodes, tops }
    }

    /// The most useful word ids under `node`: the whole range when it is small,
    /// otherwise its precomputed most frequent words.
    pub fn top_words(&self, node: u32) -> TopWords<'_> {
        let n = &self.nodes[node as usize];
        if (n.end - n.start) as usize <= TOP_PER_NODE {
            TopWords::Range(n.start..n.end)
        } else {
            TopWords::List(self.tops[n.top_off as usize..n.top_off as usize + n.top_len as usize].iter())
        }
    }
}

pub enum TopWords<'a> {
    Range(std::ops::Range<u32>),
    List(std::slice::Iter<'a, u32>),
}

impl Iterator for TopWords<'_> {
    type Item = u32;
    fn next(&mut self) -> Option<u32> {
        match self {
            TopWords::Range(r) => r.next(),
            TopWords::List(it) => it.next().copied(),
        }
    }
}
