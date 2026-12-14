//! Sort modes for children ordering and natural (digit-aware) string comparison.

use std::cmp::Ordering;

/// Natural ordering: digit runs compare numerically, other runs
/// lexicographically; numbers sort before text. Equivalent in spirit to
/// `github.com/climech/naturalsort` used by the Go original.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let av: Vec<&str> = split_chunks(a);
    let bv: Vec<&str> = split_chunks(b);
    let an: Vec<bool> = av
        .iter()
        .map(|c| c.chars().next().expect("non-empty chunk").is_ascii_digit())
        .collect();
    let bn: Vec<bool> = bv
        .iter()
        .map(|c| c.chars().next().expect("non-empty chunk").is_ascii_digit())
        .collect();
    for i in 0..av.len().min(bv.len()) {
        match (an[i], bn[i]) {
            (true, true) => {
                let x = av[i].trim_start_matches('0');
                let y = bv[i].trim_start_matches('0');
                let ord = x.len().cmp(&y.len()).then_with(|| x.cmp(y));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            (false, false) => {
                let ord = av[i].cmp(bv[i]);
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
    av.len().cmp(&bv.len())
}

fn split_chunks(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut prev_num: Option<bool> = None;
    for (i, c) in s.char_indices() {
        let is_num = c.is_ascii_digit();
        if let Some(p) = prev_num
            && p != is_num
        {
            out.push(&s[start..i]);
            start = i;
        }
        prev_num = Some(is_num);
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
/// Children ordering mode used by `Graph::sort_children`.
pub enum SortMode {
    /// Natural sort on the name (upstream default).
    Name,
    /// By node id, i.e. creation order.
    Id,
    /// Inactive first, then in progress, then completed (status sort).
    Status,
}
