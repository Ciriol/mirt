//! Shared markdown-vault parsing for the `vault_import` and `vault_health`
//! examples: index `.md` notes, extract `[[wikilinks]]` (with line numbers)
//! and resolve them against note titles.
//!
//! Parsing rules (Obsidian-style):
//! - `[[target]]`, `[[target|alias]]` (alias stripped), `[[target#fragment]]`
//!   (fragment stripped), `![[embed]]` (leading `!` ignored);
//! - wikilinks inside fenced code blocks (``` … ```) and inline code spans
//!   (`…`) are ignored: they are documentation, not real links;
//! - resolution matches either the frontmatter `title:` (clin's resolution
//!   key) or the file stem, with a fallback to the last path segment for
//!   `[[folder/note]]` targets.
//!
//! The module is deliberately **graph-agnostic**: each example builds the
//! graph representation it needs (mirt `Graph<Dag>` in `vault_import`,
//! petgraph `StableGraph` in `vault_health`). Wikilink graphs are naturally
//! cyclic (A ↔ B), so no single constrained graph fits every consumer.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// One note of the vault.
#[derive(Debug, Clone)]
pub struct Note {
    /// 1-based id (position in [`Vault::notes`] + 1).
    pub id: i64,
    /// Display title: frontmatter `title:` if present, else the file stem
    /// (this is the title clin resolves wikilinks against).
    pub title: String,
    /// Filename without the `.md` extension. Wikilinks may target either
    /// this or [`Note::title`] (clin sanitizes filenames: `—`→`_`, `/`→`_`).
    pub file_stem: String,
    /// Full path of the `.md` file.
    pub path: PathBuf,
}

/// A resolved wikilink occurrence (source note → target note).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultLink {
    /// Id of the note containing the link.
    pub from: i64,
    /// Id of the linked note.
    pub to: i64,
    /// 1-based line number in the source file.
    pub line: usize,
}

/// A wikilink pointing to a note that does not exist in the vault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenLink {
    /// File stem of the note containing the link (real filename, for
    /// `file.md:line` display).
    pub source: String,
    /// Target as written (alias/fragment stripped, unresolved).
    pub target: String,
    /// 1-based line number in the source file.
    pub line: usize,
}

/// A parsed vault: notes, resolved links and broken links. Graph-agnostic.
#[derive(Debug, Default)]
pub struct Vault {
    /// Notes sorted by title; ids are 1-based positions in this vector.
    pub notes: Vec<Note>,
    /// Note title or file stem → note id. Both the frontmatter `title:`
    /// (clin's resolution key) and the file stem are indexed.
    pub id_of: HashMap<String, i64>,
    /// All resolved link occurrences (self-loops excluded), in file order.
    /// Duplicates (same source → target written twice) are kept: each
    /// occurrence carries its own line number.
    pub links: Vec<VaultLink>,
    /// Wikilinks whose target note does not exist.
    pub broken: Vec<BrokenLink>,
    /// Self-links (`[[Title]]` inside `Title.md`), excluded from `links`.
    pub self_links: usize,
}

impl Vault {
    /// Parse all `.md` files directly inside `dir` (non-recursive).
    pub fn load(dir: &Path) -> std::io::Result<Vault> {
        let mut files: Vec<(String, PathBuf, String)> = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let p = entry?.path();
            if p.extension().is_some_and(|e| e == "md") {
                let title = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let content = std::fs::read_to_string(&p)?;
                files.push((title, p, content));
            }
        }
        Ok(Vault::build(files))
    }

    /// Build a vault from in-memory `(file_stem, path, content)` triples.
    /// Used by [`Vault::load`] and by tests.
    pub fn build(mut files: Vec<(String, PathBuf, String)>) -> Vault {
        files.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let mut vault = Vault::default();
        for (i, (stem, path, content)) in files.iter().enumerate() {
            let id = i as i64 + 1;
            let title = frontmatter_title(content).unwrap_or_else(|| stem.clone());
            vault.id_of.insert(stem.clone(), id);
            vault.id_of.insert(title.clone(), id);
            vault.notes.push(Note {
                id,
                title,
                file_stem: stem.clone(),
                path: path.clone(),
            });
        }
        for (stem, _, content) in &files {
            let from = vault.id_of[stem];
            let mut in_fence = false;
            for (idx, line) in content.lines().enumerate() {
                let line_no = idx + 1;
                if line.trim_start().starts_with("```") {
                    in_fence = !in_fence;
                    continue;
                }
                if in_fence {
                    continue;
                }
                for target in wikilink_targets(&strip_inline_code(line)) {
                    let Some(to) = resolve(&vault.id_of, &target) else {
                        vault.broken.push(BrokenLink {
                            source: stem.clone(),
                            target,
                            line: line_no,
                        });
                        continue;
                    };
                    if to == from {
                        vault.self_links += 1;
                        continue;
                    }
                    vault.links.push(VaultLink {
                        from,
                        to,
                        line: line_no,
                    });
                }
            }
        }
        vault
    }

    /// Display title of a note id.
    ///
    /// Ids are 1-based positions in [`Vault::notes`] by construction.
    pub fn title(&self, id: i64) -> &str {
        &self.notes[(id - 1) as usize].title
    }

    /// Total wikilink occurrences found (resolved + broken + self-links).
    pub fn total_wikilinks(&self) -> usize {
        self.links.len() + self.broken.len() + self.self_links
    }
}

/// Extract the `title:` of a note's frontmatter (`---` delimited block at
/// the top of the file), if any. clin resolves notes by this title.
fn frontmatter_title(content: &str) -> Option<String> {
    let mut lines = content.lines();
    if lines.next()? != "---" {
        return None;
    }
    for line in lines {
        if line == "---" {
            return None;
        }
        if let Some(rest) = line.strip_prefix("title:") {
            let t = rest.trim().trim_matches('"').trim_matches('\'');
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

/// Resolve a wikilink target to a note id: exact title match first, then
/// last path segment for `[[folder/note]]` style targets.
fn resolve(id_of: &HashMap<String, i64>, target: &str) -> Option<i64> {
    if let Some(&id) = id_of.get(target) {
        return Some(id);
    }
    target
        .rsplit('/')
        .next()
        .and_then(|last| id_of.get(last))
        .copied()
}

/// Remove inline code spans (`…`) from a line: wikilinks inside backticks
/// are documentation, not real links. Simple heuristic: toggles on each
/// backtick (a double-backtick span counts as two toggles).
fn strip_inline_code(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_code = false;
    for c in line.chars() {
        if c == '`' {
            in_code = !in_code;
            continue;
        }
        if !in_code {
            out.push(c);
        }
    }
    out
}

/// Extract `[[target]]` wikilink targets from a single line of markdown,
/// stripping alias (`[[t|alias]]` → `t`) and fragment (`[[t#frag]]` → `t`).
fn wikilink_targets(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(i) = rest.find("[[") {
        rest = &rest[i + 2..];
        let Some(j) = rest.find("]]") else { break };
        let inner = &rest[..j];
        rest = &rest[j + 2..];
        let target = inner.split('|').next().unwrap_or("");
        let target = target.split('#').next().unwrap_or("");
        let target = target.trim();
        if !target.is_empty() {
            out.push(target.to_string());
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn vault_of(contents: &[(&str, &str)]) -> Vault {
        Vault::build(
            contents
                .iter()
                .map(|(t, c)| {
                    (
                        t.to_string(),
                        PathBuf::from(format!("{t}.md")),
                        c.to_string(),
                    )
                })
                .collect(),
        )
    }

    #[test]
    fn extracts_basic_alias_fragment_embed() {
        let targets = wikilink_targets("see [[a]] and [[b|alias]] and [[c#frag]] and ![[d]]");
        assert_eq!(targets, vec!["a", "b", "c", "d"]);
    }

    #[test]
    fn ignores_empty_and_unclosed() {
        assert!(wikilink_targets("[[]] and [[x").is_empty());
        assert!(wikilink_targets("no links").is_empty());
    }

    #[test]
    fn strips_inline_code() {
        assert_eq!(strip_inline_code("a `[[b]]` c"), "a  c");
        assert!(wikilink_targets(&strip_inline_code("a `[[b]]` c")).is_empty());
    }

    #[test]
    fn skips_fenced_code_blocks() {
        let v = vault_of(&[("note", "real [[a]]\n```\n[[fake]]\n```\n")]);
        assert_eq!(v.links.len(), 0); // "a" does not exist → broken
        assert_eq!(v.broken.len(), 1);
        assert_eq!(v.broken[0].target, "a");
        assert_eq!(v.broken[0].line, 1);
    }

    #[test]
    fn resolves_exact_and_path_segment() {
        let v = vault_of(&[
            ("note", "[[other]] and [[dir/other]]"),
            ("other", "no links"),
        ]);
        // ids sorted by title: note=1, other=2
        assert_eq!(v.links.len(), 2);
        assert!(v.links.iter().all(|l| l.from == 1 && l.to == 2));
        assert!(v.broken.is_empty());
    }

    #[test]
    fn records_broken_with_line_and_self_links() {
        let v = vault_of(&[("a", "line one\n[[missing]]\n[[a]]"), ("b", "[[a]]")]);
        // ids: a=1, b=2
        assert_eq!(v.broken.len(), 1);
        assert_eq!(v.broken[0].source, "a");
        assert_eq!(v.broken[0].target, "missing");
        assert_eq!(v.broken[0].line, 2);
        assert_eq!(v.self_links, 1);
        assert_eq!(v.links.len(), 1); // b → a only
        assert_eq!(v.total_wikilinks(), 3);
    }

    #[test]
    fn assigns_ids_by_sorted_title() {
        let v = vault_of(&[("zeta", ""), ("alpha", "")]);
        assert_eq!(v.notes[0].title, "alpha");
        assert_eq!(v.notes[0].id, 1);
        assert_eq!(v.notes[1].title, "zeta");
        assert_eq!(v.title(2), "zeta");
    }

    #[test]
    fn indexes_frontmatter_title_and_file_stem() {
        // clin sanitizes filenames (`—`→`_`) but resolves wikilinks against
        // the frontmatter title: both keys must resolve to the same note.
        let v = vault_of(&[
            (
                "53 - Plan _ vault_health",
                "---\ntitle: 53 - Plan — vault_health\nupdated_at: 1\n---\n\nsee [[Other]]",
            ),
            (
                "Other",
                "---\ntitle: Other Note\n---\n\n[[53 - Plan — vault_health]]",
            ),
        ]);
        // ids sorted by file stem: "53 ..." = 1, "Other" = 2
        assert_eq!(v.title(1), "53 - Plan — vault_health");
        assert_eq!(v.notes[0].file_stem, "53 - Plan _ vault_health");
        assert_eq!(v.id_of["53 - Plan — vault_health"], 1);
        assert_eq!(v.id_of["53 - Plan _ vault_health"], 1);
        // both directions resolve: no broken links
        assert!(v.broken.is_empty());
        assert_eq!(v.links.len(), 2);
        assert!(v.links.iter().all(|l| l.from != l.to));
    }

    #[test]
    fn broken_link_source_is_the_file_stem() {
        let v = vault_of(&[("real_file", "---\ntitle: Display Title\n---\n\n[[missing]]")]);
        assert_eq!(v.broken[0].source, "real_file");
        assert_eq!(v.broken[0].line, 5);
    }
}
