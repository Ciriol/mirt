//! Vault health diagnostic: analyze a markdown vault (Obsidian/Logseq/
//! clin-rs style) and report orphan notes, broken wikilinks, hub notes and
//! backlinks — plus a **constraint verdict**: which mirt constraint the
//! vault's link structure satisfies, and when it doesn't, how many links a
//! `Graph<Dag>` import would silently drop.
//!
//! Design notes:
//! - Metrics (orphans, hubs, backlinks) are computed on the **complete
//!   parsed link set** (`demos::vault::Vault`), not on a constrained graph:
//!   wikilink graphs are naturally cyclic (A ↔ B) and a `Graph<Dag>` import
//!   is lossy (see `vault_import`).
//! - The full-fidelity graph layer is a **petgraph `StableGraph`** (cycles
//!   OK): cyclic detection, strongly-connected clusters (groups of mutually
//!   linked notes) and transitive backlinks. mirt keeps the constrained
//!   side: `detect_constraint` builds a `Graph<Dag>` to measure import loss
//!   and check diamonds — the "router" logic (mirt if the data satisfies a
//!   constraint, petgraph otherwise) that an import helper could generalize.
//!
//! Run with:
//! ```text
//! cargo run --example vault_health --features petgraph-compat -- <vault>
//! cargo run --example vault_health --features petgraph-compat -- <vault> --json
//! cargo run --example vault_health --features petgraph-compat -- <vault> --backlinks "Index" --depth 2
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)] // examples are allowed to unwrap/expect

#[path = "demos/mod.rs"]
mod demos;

use demos::vault::Vault;
use mirt_core::constraints::Dag;
use mirt_core::model::{Graph, LinkError, Node};
use petgraph::Direction;
use petgraph::algo::{is_cyclic_directed, tarjan_scc};
use petgraph::graph::NodeIndex;
use petgraph::stable_graph::StableGraph;
use petgraph::visit::EdgeRef;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;

/// Which mirt constraint the vault's link structure satisfies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConstraintVerdict {
    /// No cycle, no diamond: `Graph<Multitree>` accepts every link.
    Multitree,
    /// No cycle but diamonds present: `Graph<Dag>` fits, `Multitree` would
    /// reject some links.
    Dag,
    /// Cycles present: no mirt constraint fits. `Graph<Dag>` import would
    /// drop this many links (order-dependent estimate, same semantics as
    /// `vault_import`). Hand the full graph to petgraph.
    Cyclic(usize),
}

impl ConstraintVerdict {
    fn as_str(&self) -> &'static str {
        match self {
            ConstraintVerdict::Multitree => "multitree",
            ConstraintVerdict::Dag => "dag",
            ConstraintVerdict::Cyclic(_) => "none (cyclic)",
        }
    }
}

/// Detect the strongest mirt constraint satisfied by the resolved links.
///
/// Each link is classified with [`Graph::validate_new_link`] — which always
/// runs the constraint checks, even when the `unchecked` feature makes
/// [`Graph::link`] skip them — and only accepted edges are linked, so the
/// verdict is identical with or without `unchecked`.
fn detect_constraint(v: &Vault) -> ConstraintVerdict {
    let mut g: Graph<Dag> = Graph::new();
    for n in &v.notes {
        g.add_node(Node::new(n.id, n.title.clone()));
    }
    let mut lost = 0usize;
    for l in &v.links {
        match g.validate_new_link(l.from, l.to) {
            Ok(()) => {
                let _ = g.link(l.from, l.to);
            }
            Err(LinkError::Cycle) => lost += 1,
            Err(_) => {} // duplicate edge: already present, not lost
        }
    }
    if lost > 0 {
        return ConstraintVerdict::Cyclic(lost);
    }
    if g.has_diamond() {
        ConstraintVerdict::Dag
    } else {
        ConstraintVerdict::Multitree
    }
}

/// Ids of notes with no resolved link in either direction (isolated
/// notes). A note whose only wikilinks are broken or self-links counts
/// as orphan: it has no real connection.
fn find_orphans(v: &Vault) -> Vec<i64> {
    let mut linked: HashSet<i64> = HashSet::new();
    for l in &v.links {
        linked.insert(l.from);
        linked.insert(l.to);
    }
    v.notes
        .iter()
        .filter(|n| !linked.contains(&n.id))
        .map(|n| n.id)
        .collect()
}

/// Top-`top_n` notes by total degree (distinct in + out neighbors),
/// as `(id, in_degree, out_degree)`. Ties broken by ascending id.
fn find_hubs(v: &Vault, top_n: usize) -> Vec<(i64, usize, usize)> {
    let mut out: HashMap<i64, HashSet<i64>> = HashMap::new();
    let mut inc: HashMap<i64, HashSet<i64>> = HashMap::new();
    for l in &v.links {
        out.entry(l.from).or_default().insert(l.to);
        inc.entry(l.to).or_default().insert(l.from);
    }
    let mut degrees: Vec<(i64, usize, usize)> = v
        .notes
        .iter()
        .map(|n| {
            (
                n.id,
                inc.get(&n.id).map_or(0, HashSet::len),
                out.get(&n.id).map_or(0, HashSet::len),
            )
        })
        .collect();
    degrees.sort_by(|a, b| (b.1 + b.2).cmp(&(a.1 + a.2)).then_with(|| a.0.cmp(&b.0)));
    degrees.truncate(top_n);
    degrees
}

/// Direct backlinks of a note: distinct sources linking to it, with the
/// first line number of the link. Sorted by ascending source id.
fn direct_backlinks(v: &Vault, id: i64) -> Vec<(i64, usize)> {
    let mut first_line: HashMap<i64, usize> = HashMap::new();
    for l in &v.links {
        if l.to == id {
            first_line
                .entry(l.from)
                .and_modify(|e| *e = (*e).min(l.line))
                .or_insert(l.line);
        }
    }
    let mut out: Vec<(i64, usize)> = first_line.into_iter().collect();
    out.sort_by_key(|(id, _)| *id);
    out
}

/// Build the full-fidelity petgraph layer: one node per note (added in id
/// order, so `NodeIndex::new(id - 1)` maps to note `id`), one edge per
/// distinct resolved link — cycles included.
fn build_petgraph(v: &Vault) -> StableGraph<String, ()> {
    let mut g = StableGraph::new();
    for n in &v.notes {
        g.add_node(n.title.clone());
    }
    let mut seen: HashSet<(i64, i64)> = HashSet::new();
    for l in &v.links {
        if seen.insert((l.from, l.to)) {
            g.add_edge(
                NodeIndex::new((l.from - 1) as usize),
                NodeIndex::new((l.to - 1) as usize),
                (),
            );
        }
    }
    g
}

/// Backlinks of a note within `depth` hops, following **incoming** edges of
/// the petgraph layer (cycles OK): returns `(note_id, distance)` with
/// distance 1 = direct backlinks. Sorted by ascending id.
fn backlinks_within(g: &StableGraph<String, ()>, id: i64, depth: usize) -> Vec<(i64, usize)> {
    let start = NodeIndex::new((id - 1) as usize);
    let mut dist: HashMap<NodeIndex, usize> = HashMap::new();
    dist.insert(start, 0);
    let mut queue = VecDeque::from([start]);
    while let Some(cur) = queue.pop_front() {
        let d = dist[&cur];
        if d >= depth {
            continue;
        }
        for e in g.edges_directed(cur, Direction::Incoming) {
            let src = e.source();
            if let std::collections::hash_map::Entry::Vacant(entry) = dist.entry(src) {
                entry.insert(d + 1);
                queue.push_back(src);
            }
        }
    }
    let mut out: Vec<(i64, usize)> = dist
        .into_iter()
        .filter(|(n, _)| *n != start)
        .map(|(n, d)| (n.index() as i64 + 1, d))
        .collect();
    out.sort_by_key(|(id, _)| *id);
    out
}

/// Levenshtein distance between two strings (case-insensitive, per char).
fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.to_lowercase().chars().collect();
    let b: Vec<char> = b.to_lowercase().chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for (i, &ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Closest existing note title within edit-distance threshold (2, or 3 for
/// targets of 8+ chars) — the "did you mean" suggestion for broken links.
fn suggest(target: &str, v: &Vault) -> Option<String> {
    let threshold = if target.chars().count() >= 8 { 3 } else { 2 };
    v.notes
        .iter()
        .map(|n| (levenshtein(target, &n.title), n.title.as_str()))
        .filter(|(d, _)| *d <= threshold)
        .min_by(|(d1, t1), (d2, t2)| d1.cmp(d2).then_with(|| t1.cmp(t2)))
        .map(|(_, t)| t.to_string())
}

/// Resolve a `--backlinks` note argument to a note id: exact title match,
/// then case-insensitive scan.
fn resolve_note(v: &Vault, name: &str) -> Option<i64> {
    if let Some(&id) = v.id_of.get(name) {
        return Some(id);
    }
    v.notes
        .iter()
        .find(|n| n.title.eq_ignore_ascii_case(name))
        .map(|n| n.id)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(vault_arg) = args.next() else {
        eprintln!(
            "usage: vault_health <vault_dir> [--json] [--top N] [--backlinks NOTE] [--depth N]"
        );
        std::process::exit(2);
    };
    let mut json = false;
    let mut top: usize = 10;
    let mut depth: usize = 2;
    let mut backlinks_note: Option<String> = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--json" => json = true,
            "--top" => {
                top = args.next().and_then(|v| v.parse().ok()).unwrap_or(10);
            }
            "--depth" => {
                depth = args.next().and_then(|v| v.parse().ok()).unwrap_or(2);
            }
            "--backlinks" => backlinks_note = args.next(),
            other => {
                eprintln!("unknown argument: {other}");
                std::process::exit(2);
            }
        }
    }

    let v = Vault::load(Path::new(&vault_arg)).unwrap_or_else(|e| {
        eprintln!("error reading vault: {e}");
        std::process::exit(1);
    });
    let pg = build_petgraph(&v);
    let verdict = detect_constraint(&v);
    let cyclic = is_cyclic_directed(&pg);
    let sccs = tarjan_scc(&pg);
    let clusters: Vec<&Vec<NodeIndex>> = sccs.iter().filter(|s| s.len() > 1).collect();
    let largest_scc = sccs.iter().map(Vec::len).max().unwrap_or(0);

    let orphans = find_orphans(&v);
    let hubs = find_hubs(&v, top);
    let broken: Vec<(&demos::vault::BrokenLink, Option<String>)> = v
        .broken
        .iter()
        .map(|b| (b, suggest(&b.target, &v)))
        .collect();

    let backlinks = backlinks_note.as_ref().map(|name| {
        let id = resolve_note(&v, name).unwrap_or_else(|| {
            eprintln!("note not found: {name}");
            std::process::exit(2);
        });
        (id, backlinks_within(&pg, id, depth))
    });

    if json {
        print_json(
            &vault_arg,
            &v,
            verdict,
            cyclic,
            &clusters,
            largest_scc,
            &orphans,
            &hubs,
            &broken,
            backlinks.as_ref(),
            depth,
        );
    } else {
        print_text(
            &vault_arg,
            &v,
            verdict,
            cyclic,
            &clusters,
            largest_scc,
            &orphans,
            &hubs,
            &broken,
            backlinks.as_ref(),
            depth,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn print_text(
    vault_arg: &str,
    v: &Vault,
    verdict: ConstraintVerdict,
    cyclic: bool,
    clusters: &[&Vec<NodeIndex>],
    largest_scc: usize,
    orphans: &[i64],
    hubs: &[(i64, usize, usize)],
    broken: &[(&demos::vault::BrokenLink, Option<String>)],
    backlinks: Option<&(i64, Vec<(i64, usize)>)>,
    depth: usize,
) {
    println!("vault: {vault_arg}");
    println!("notes: {}", v.notes.len());
    println!(
        "wikilinks: {} (resolved {}, broken {}, self-links {})",
        v.total_wikilinks(),
        v.links.len(),
        v.broken.len(),
        v.self_links
    );
    let verdict_text = match verdict {
        ConstraintVerdict::Multitree => "satisfies Multitree (no cycle, no diamond)",
        ConstraintVerdict::Dag => {
            "acyclic with diamonds — Graph<Dag> fits, Multitree would reject links"
        }
        ConstraintVerdict::Cyclic(_) => "cyclic — no mirt constraint fits",
    };
    println!(
        "structure: {verdict_text} (petgraph: cyclic={cyclic}, {} mutually-linked clusters, largest SCC: {largest_scc} notes)",
        clusters.len()
    );
    if let ConstraintVerdict::Cyclic(lost) = verdict {
        println!(
            "  mirt import: Graph<Dag> would drop {lost}/{} resolved links → hand the full graph to petgraph",
            v.links.len()
        );
    }
    if !clusters.is_empty() {
        println!("mutually-linked clusters (SCC size > 1):");
        for c in clusters.iter().take(5) {
            let names: Vec<&str> = c.iter().map(|&n| v.title(n.index() as i64 + 1)).collect();
            println!("  - {} notes: {}", c.len(), names.join(", "));
        }
    }

    println!("\norphan notes ({}):", orphans.len());
    for &id in orphans {
        println!("  - \"{}\"", v.title(id));
    }

    println!("\nbroken links ({}):", broken.len());
    for (b, suggestion) in broken {
        match suggestion {
            Some(s) => println!(
                "  - \"{}.md:{}\" → [[{}]] (did you mean \"{s}\"?)",
                b.source, b.line, b.target
            ),
            None => println!("  - \"{}.md:{}\" → [[{}]]", b.source, b.line, b.target),
        }
    }

    println!("\ntop {} hubs (by total degree):", hubs.len());
    for (rank, (id, inc, out)) in hubs.iter().enumerate() {
        println!(
            "  {}. \"{}\" (in: {inc}, out: {out}, total: {})",
            rank + 1,
            v.title(*id),
            inc + out
        );
    }

    if let Some((id, links)) = backlinks {
        let direct: Vec<&(i64, usize)> = links.iter().filter(|(_, d)| *d == 1).collect();
        let transitive: Vec<&(i64, usize)> = links.iter().filter(|(_, d)| *d > 1).collect();
        println!(
            "\nbacklinks for \"{}\" (depth {depth}): {} total",
            v.title(*id),
            links.len()
        );
        println!("  direct ({}):", direct.len());
        for (src, _) in &direct {
            let line = direct_backlinks(v, *id)
                .iter()
                .find(|(s, _)| *s == *src)
                .map(|(_, l)| *l)
                .unwrap_or(0);
            println!("    - \"{}\" (line {line})", v.title(*src));
        }
        if !transitive.is_empty() {
            println!("  transitive ({}):", transitive.len());
            for (src, d) in &transitive {
                println!("    - \"{}\" (distance {d})", v.title(*src));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn print_json(
    vault_arg: &str,
    v: &Vault,
    verdict: ConstraintVerdict,
    cyclic: bool,
    clusters: &[&Vec<NodeIndex>],
    largest_scc: usize,
    orphans: &[i64],
    hubs: &[(i64, usize, usize)],
    broken: &[(&demos::vault::BrokenLink, Option<String>)],
    backlinks: Option<&(i64, Vec<(i64, usize)>)>,
    depth: usize,
) {
    let lost = match verdict {
        ConstraintVerdict::Cyclic(lost) => lost,
        _ => 0,
    };
    let report = serde_json::json!({
        "vault": vault_arg,
        "notes": v.notes.len(),
        "wikilinks": {
            "total": v.total_wikilinks(),
            "resolved": v.links.len(),
            "broken": v.broken.len(),
            "self_links": v.self_links,
        },
        "structure": {
            "cyclic": cyclic,
            "mirt_constraint": verdict.as_str(),
            "mirt_dag_links_lost": lost,
            "scc_clusters": clusters.len(),
            "largest_scc": largest_scc,
        },
        "orphans": orphans.iter().map(|&id| v.title(id)).collect::<Vec<_>>(),
        "broken_links": broken.iter().map(|(b, s)| serde_json::json!({
            "source": b.source,
            "line": b.line,
            "target": b.target,
            "suggestion": s,
        })).collect::<Vec<_>>(),
        "hubs": hubs.iter().map(|(id, inc, out)| serde_json::json!({
            "title": v.title(*id),
            "in": inc,
            "out": out,
            "total": inc + out,
        })).collect::<Vec<_>>(),
        "backlinks": backlinks.map(|(id, links)| serde_json::json!({
            "note": v.title(*id),
            "depth": depth,
            "direct": links.iter().filter(|(_, d)| *d == 1)
                .map(|(s, _)| v.title(*s)).collect::<Vec<_>>(),
            "transitive": links.iter().filter(|(_, d)| *d > 1)
                .map(|(s, d)| serde_json::json!({"title": v.title(*s), "distance": d}))
                .collect::<Vec<_>>(),
        })),
    });
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Fixture vault (ids assigned by sorted title):
    ///   a=1, b=2, broken-source=3, index=4, orphan=5
    ///   index → a, b ; a → b, index (cycle index ↔ a) ;
    ///   broken-source → a, [[missing]] ; b, orphan → no links.
    fn fixture() -> Vault {
        Vault::build(vec![
            (
                "index".to_string(),
                PathBuf::from("index.md"),
                "see [[a]] and [[b]]".to_string(),
            ),
            (
                "a".to_string(),
                PathBuf::from("a.md"),
                "[[b]] and back [[index]]".to_string(),
            ),
            (
                "b".to_string(),
                PathBuf::from("b.md"),
                "no links".to_string(),
            ),
            (
                "orphan".to_string(),
                PathBuf::from("orphan.md"),
                "isolated".to_string(),
            ),
            (
                "broken-source".to_string(),
                PathBuf::from("broken.md"),
                "[[missing]] and [[a]]".to_string(),
            ),
        ])
    }

    #[test]
    fn orphans_are_notes_without_any_resolved_link() {
        let v = fixture();
        // orphan (5) is isolated; every other note has ≥ 1 resolved link.
        assert_eq!(find_orphans(&v), vec![5]);
    }

    #[test]
    fn orphan_with_only_incoming_or_outgoing_link_is_not_orphan() {
        let v = Vault::build(vec![
            (
                "src".to_string(),
                PathBuf::from("s.md"),
                "[[dst]]".to_string(),
            ),
            ("dst".to_string(), PathBuf::from("d.md"), String::new()),
        ]);
        assert!(find_orphans(&v).is_empty());
    }

    #[test]
    fn hubs_rank_by_total_degree() {
        let v = fixture();
        let hubs = find_hubs(&v, 10);
        // a: in {index, broken-source}=2, out {b, index}=2 → total 4 (rank 1)
        assert_eq!(hubs[0], (1, 2, 2));
        // index: in {a}=1, out {a, b}=2 → total 3
        assert_eq!(hubs[1], (4, 1, 2));
        // top_n larger than the vault returns all notes
        assert_eq!(hubs.len(), 5);
        assert_eq!(find_hubs(&v, 1).len(), 1);
    }

    #[test]
    fn direct_backlinks_list_distinct_sources_with_first_line() {
        let v = fixture();
        // b (id 2) is linked by a (line 1) and index (line 1)
        assert_eq!(direct_backlinks(&v, 2), vec![(1, 1), (4, 1)]);
        // orphan has no backlinks
        assert!(direct_backlinks(&v, 5).is_empty());
    }

    #[test]
    fn transitive_backlinks_respect_depth_and_cycles() {
        let v = fixture();
        let pg = build_petgraph(&v);
        // backlinks of b (id 2) within depth 2:
        //   distance 1: a (1), index (4)
        //   distance 2: broken-source (3) via a; index ↔ a cycle must not loop
        let bl = backlinks_within(&pg, 2, 2);
        assert_eq!(bl, vec![(1, 1), (3, 2), (4, 1)]);
        // depth 1 = direct only
        assert_eq!(backlinks_within(&pg, 2, 1), vec![(1, 1), (4, 1)]);
    }

    #[test]
    fn detect_constraint_reports_cycles_with_loss_estimate() {
        let v = fixture();
        // index → a would close the cycle a → index: exactly 1 link lost.
        assert_eq!(detect_constraint(&v), ConstraintVerdict::Cyclic(1));
    }

    #[test]
    fn detect_constraint_accepts_chain_as_multitree() {
        let v = Vault::build(vec![
            ("x".to_string(), PathBuf::from("x.md"), "[[y]]".to_string()),
            ("y".to_string(), PathBuf::from("y.md"), "[[z]]".to_string()),
            ("z".to_string(), PathBuf::from("z.md"), String::new()),
        ]);
        assert_eq!(detect_constraint(&v), ConstraintVerdict::Multitree);
    }

    #[test]
    fn detect_constraint_flags_diamonds_as_dag_only() {
        // r → a, r → b, a → c, b → c : acyclic but two paths r → c.
        let v = Vault::build(vec![
            (
                "r".to_string(),
                PathBuf::from("r.md"),
                "[[a]] [[b]]".to_string(),
            ),
            ("a".to_string(), PathBuf::from("a.md"), "[[c]]".to_string()),
            ("b".to_string(), PathBuf::from("b.md"), "[[c]]".to_string()),
            ("c".to_string(), PathBuf::from("c.md"), String::new()),
        ]);
        assert_eq!(detect_constraint(&v), ConstraintVerdict::Dag);
    }

    #[test]
    fn levenshtein_is_case_insensitive() {
        assert_eq!(levenshtein("kitten", "sitting"), 3);
        assert_eq!(levenshtein("Ab", "ab"), 0);
        assert_eq!(levenshtein("", "abc"), 3);
    }

    #[test]
    fn suggest_finds_close_titles_only() {
        let v = fixture();
        assert_eq!(suggest("indx", &v).as_deref(), Some("index"));
        assert_eq!(suggest("zzzzzzzz", &v), None);
    }

    #[test]
    fn resolve_note_exact_then_case_insensitive() {
        let v = fixture();
        assert_eq!(resolve_note(&v, "index"), Some(4));
        assert_eq!(resolve_note(&v, "Index"), Some(4));
        assert_eq!(resolve_note(&v, "nope"), None);
    }
}
