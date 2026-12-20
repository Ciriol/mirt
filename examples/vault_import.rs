//! Import a markdown vault (Obsidian/Logseq/clin-rs style) into a mirt
//! `Graph<Dag>`: each `.md` note is a node, each `[[wikilink]]` is an edge
//! note -> target. Wikilink graphs are naturally cyclic (A ↔ B), hence `Dag`
//! (the strict `Multitree` would reject back-edges as cycles).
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

use mirt_core::constraints::Dag;
use mirt_core::model::{Graph, LinkError, Node};
use std::collections::HashMap;

/// Extract `[[target]]` / `[[target|alias]]` wikilinks from markdown text.
fn wikilinks(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("[[") {
        rest = &rest[i + 2..];
        let Some(j) = rest.find("]]") else { break };
        let inner = &rest[..j];
        rest = &rest[j + 2..];
        let target = inner.split('|').next().unwrap_or("").trim();
        if !target.is_empty() {
            out.push(target.to_string());
        }
    }
    out
}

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

    // index notes by title (filename without .md)
    let mut files: Vec<(String, std::path::PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(&vault).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().is_some_and(|e| e == "md") {
            let title = p.file_stem().unwrap().to_string_lossy().to_string();
            files.push((title, p));
        }
    }
    files.sort();
    let mut id_of: HashMap<String, i64> = HashMap::new();
    let mut g: Graph<Dag> = Graph::new();
    for (i, (title, _)) in files.iter().enumerate() {
        id_of.insert(title.clone(), i as i64 + 1);
        g.add_node(Node::new(i as i64 + 1, title.clone()));
    }

    let mut total_links = 0usize;
    let mut kept = 0usize;
    let mut cycles = 0usize;
    let mut dangling = 0usize;
    for (title, path) in &files {
        let text = std::fs::read_to_string(path).unwrap();
        for target in wikilinks(&text) {
            total_links += 1;
            let Some(&to) = id_of.get(&target) else {
                dangling += 1; // link to a note that doesn't exist
                continue;
            };
            let from = id_of[title];
            match g.link(from, to) {
                Ok(()) => kept += 1,
                Err(LinkError::Cycle) => cycles += 1, // back-edge in the link graph
                Err(_) => {}
            }
        }
    }

    println!("vault: {vault}");
    println!("notes: {}", files.len());
    println!(
        "wikilinks: {total_links} (kept {kept}, cyclic skipped {cycles}, dangling {dangling})"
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
