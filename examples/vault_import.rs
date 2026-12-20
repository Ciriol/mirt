//! Import a markdown vault (Obsidian/Logseq/clin-rs style) into a mirt
//! `Graph<Dag>`: each `.md` note is a node, each `[[wikilink]]` is an edge
//! note -> target. Wikilink graphs are naturally cyclic (A ↔ B), hence `Dag`
//! (the strict `Multitree` would reject back-edges as cycles) — links that
//! would close a cycle are skipped and counted, not silently dropped.
//!
//! Parsing (shared with `vault_health`) lives in `demos::vault`: alias and
//! fragment stripping, fenced-code/inline-code skipping, path-segment
//! fallback. See that module for the exact rules.
//!
//! Run with:
//! ```text
//! cargo run --example vault_import -- ~/Documents/Vaults-clin/mirt\ Vault
//! cargo run --example vault_import -- <vault> --svg docs/assets/vault.svg
//! ```
//!
//! Prints aggregate stats only (note/link counts, cycles skipped, diamonds,
//! longest reference chain) — never note contents.

#![allow(clippy::unwrap_used)] // examples are allowed to unwrap

#[path = "demos/mod.rs"]
mod demos;

use demos::vault::Vault;
use mirt_core::constraints::Dag;
use mirt_core::model::{Graph, LinkError, Node};
use std::path::Path;

fn main() {
    let mut args = std::env::args().skip(1);
    let vault = args.next().unwrap_or_else(|| {
        eprintln!("usage: vault_import <vault_dir> [--svg out.svg]");
        std::process::exit(2);
    });
    let mut svg_path: Option<String> = None;
    let mut entropy = false;
    while let Some(a) = args.next() {
        if a == "--svg" {
            svg_path = args.next();
        } else if a == "--entropy" {
            entropy = true;
        }
    }

    let v = Vault::load(Path::new(&vault)).unwrap_or_else(|e| {
        eprintln!("error reading vault: {e}");
        std::process::exit(1);
    });

    // Build the Graph<Dag> from the resolved links, in file order: links
    // that would close a cycle are rejected by the Dag constraint.
    let mut g: Graph<Dag> = Graph::new();
    for n in &v.notes {
        g.add_node(Node::new(n.id, n.title.clone()));
    }
    let mut kept = 0usize;
    let mut cycles = 0usize;
    for l in &v.links {
        match g.link(l.from, l.to) {
            Ok(()) => kept += 1,
            Err(LinkError::Cycle) => cycles += 1, // back-edge in the link graph
            Err(_) => {}                          // duplicate / self-loop
        }
    }

    println!("vault: {vault}");
    println!("notes: {}", v.notes.len());
    println!(
        "wikilinks: {} (kept {kept}, cyclic skipped {cycles}, dangling {})",
        v.total_wikilinks(),
        v.broken.len()
    );
    println!("has_back_edge: {}", g.has_back_edge());
    println!("has_diamond: {}", g.has_diamond());
    println!("roots: {}", g.root_ids().len());
    let (chain, len) = g
        .dag_longest_path(None, |_, _| 1.0)
        .map(|(p, l)| (p.len(), l))
        .unwrap_or((0, 0.0));
    println!("longest reference chain: {chain} notes (dag_longest_path)");
    let _ = len;
    if let Some((path, _)) = g.dag_longest_path(None, |_, _| 1.0) {
        let names: Vec<&str> = path
            .iter()
            .map(|&id| g.get(id).unwrap().name.as_str())
            .collect();
        println!("chain: {}", names.join(" -> "));
    }

    if entropy {
        println!(
            "entropy: H(out-degree) = {:.3} bits",
            g.out_degree_entropy()
        );
        println!(
            "entropy: H(in-degree)  = {:.3} bits (normalized {:.3})",
            g.in_degree_entropy(),
            g.normalized_in_degree_entropy()
        );
        println!(
            "entropy: random-walk rate = {:.3} bits/step",
            g.random_walk_entropy_rate(200)
        );
    }

    if let Some(out) = svg_path {
        demos::write_svg(&g, "Vault de notes (liens [[wikilinks]])", &out);
    }
}
