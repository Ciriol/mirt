//! Sort modes for children ordering and natural (digit-aware) string comparison.

use std::cmp::Ordering;

/// Natural ordering: digit runs compare numerically, other runs
/// lexicographically; numbers sort before text. Equivalent in spirit to
/// `github.com/climech/naturalsort` used by the Go original.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let av: Vec<&str> = split_chunks(a);
    let bv: Vec<&str> = split_chunks(b);
    // `split_chunks` never emits an empty chunk (transitions happen at
    // strictly increasing char indices and the final push is guarded by
    // `start < s.len()`), so the first char always exists. `is_some_and`
    // keeps that invariant panic-free instead of `expect("non-empty chunk")`
    // (F7, MR-4 — crate-wide `expect_used = "deny"`); on the unreachable
    // empty-chunk case it classifies as non-digit instead of panicking.
    let an: Vec<bool> = av
        .iter()
        .map(|c| c.chars().next().is_some_and(|ch| ch.is_ascii_digit()))
        .collect();
    let bn: Vec<bool> = bv
        .iter()
        .map(|c| c.chars().next().is_some_and(|ch| ch.is_ascii_digit()))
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Invariant guarding the `is_some_and` in `natural_cmp` (F7, MR-4):
    /// transitions happen at strictly increasing char indices and the final
    /// push is guarded by `start < s.len()`, so no input — including empty,
    /// unicode or emoji — ever yields an empty chunk.
    #[test]
    fn split_chunks_never_emits_empty_chunks() {
        for s in [
            "",
            "a",
            "1",
            "0",
            "ab",
            "a1",
            "1a",
            "a1b2",
            "007",
            "x0y",
            "123abc456",
            "é1è2",
            "a😀1b",
            "  42  ",
        ] {
            for chunk in split_chunks(s) {
                assert!(!chunk.is_empty(), "empty chunk emitted from {s:?}");
            }
        }
    }

    /// Behavior guard for the `expect` → `is_some_and` refactor (F7, MR-4):
    /// ordering semantics must be unchanged on every reachable input.
    #[test]
    fn natural_cmp_semantics_unchanged() {
        // digit runs compare numerically (trimmed length, then lexicographic)
        assert_eq!(natural_cmp("a2", "a10"), Ordering::Less);
        assert_eq!(natural_cmp("a10", "a2"), Ordering::Greater);
        assert_eq!(natural_cmp("a1b2", "a1b10"), Ordering::Less);
        assert_eq!(natural_cmp("é2", "é10"), Ordering::Less);
        // numbers sort before text
        assert_eq!(natural_cmp("1a", "a1"), Ordering::Less);
        assert_eq!(natural_cmp("a1", "1a"), Ordering::Greater);
        // text runs compare lexicographically
        assert_eq!(natural_cmp("b", "a"), Ordering::Greater);
        // leading zeros are ignored (trimmed comparison)
        assert_eq!(natural_cmp("a07", "a7"), Ordering::Equal);
        // fewer chunks first on a shared prefix
        assert_eq!(natural_cmp("a", "a1"), Ordering::Less);
        // empty inputs
        assert_eq!(natural_cmp("", ""), Ordering::Equal);
        assert_eq!(natural_cmp("", "a"), Ordering::Less);
        assert_eq!(natural_cmp("a1", "a1"), Ordering::Equal);
    }

    /// C3 (lot 2, note 119): digit runs compare by trimmed length first,
    /// then lexicographically — purely string-based, so arbitrarily long
    /// numbers never overflow (no integer parsing in `natural_cmp`).
    #[test]
    fn natural_cmp_long_digit_runs_never_overflow() {
        // 20 digits vs 21 digits: length decides before lexicographic order
        assert_eq!(
            natural_cmp("a99999999999999999999", "a100000000000000000000"),
            Ordering::Less
        );
        // same length: lexicographic on the trimmed runs
        assert_eq!(natural_cmp("a12", "a13"), Ordering::Less);
        assert_eq!(natural_cmp("a99", "a100"), Ordering::Less); // 2 vs 3 digits
        // beyond u64::MAX: still compared as strings, no overflow
        assert_eq!(
            natural_cmp("a18446744073709551616", "a18446744073709551615"),
            Ordering::Greater
        );
        assert_eq!(
            natural_cmp("a18446744073709551615", "a18446744073709551616"),
            Ordering::Less
        );
    }

    /// C3 (lot 2): numbers sort before text at ANY chunk position, not just
    /// the first one.
    #[test]
    fn natural_cmp_numbers_before_text_at_any_position() {
        assert_eq!(natural_cmp("a1", "ab"), Ordering::Less);
        assert_eq!(natural_cmp("ab", "a1"), Ordering::Greater);
        assert_eq!(natural_cmp("x9y", "xay"), Ordering::Less);
        assert_eq!(natural_cmp("xay", "x9y"), Ordering::Greater);
    }

    /// C3 (lot 2): only ASCII digits are numeric; unicode digits (e.g.
    /// fullwidth １２) are text chunks, so numbers still sort first.
    #[test]
    fn natural_cmp_unicode_digits_are_text() {
        assert_eq!(natural_cmp("１２", "2"), Ordering::Greater);
        assert_eq!(natural_cmp("2", "１２"), Ordering::Less);
        assert_eq!(natural_cmp("a１２", "a2"), Ordering::Greater);
        // two unicode-digit strings compare lexicographically as text
        assert_eq!(natural_cmp("１２", "１３"), Ordering::Less);
    }

    /// C3 (lot 2): text runs compare bytewise (case-sensitive).
    #[test]
    fn natural_cmp_case_sensitive_text_runs() {
        assert_eq!(natural_cmp("A", "a"), Ordering::Less); // 'A' (65) < 'a' (97)
        assert_eq!(natural_cmp("aB", "ab"), Ordering::Less);
        assert_eq!(natural_cmp("ab", "aB"), Ordering::Greater);
    }

    /// C3 (lot 2): leading zeros are ignored, including all-zero runs
    /// (which trim to an empty run and compare equal to each other).
    #[test]
    fn natural_cmp_leading_zeros_variants() {
        assert_eq!(natural_cmp("a000", "a0"), Ordering::Equal);
        assert_eq!(natural_cmp("007", "7"), Ordering::Equal);
        assert_eq!(natural_cmp("a0b", "a00b"), Ordering::Equal);
        assert_eq!(natural_cmp("a0", "a1"), Ordering::Less); // 0 < 1 numerically
    }
}
