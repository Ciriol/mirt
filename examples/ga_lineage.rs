//! Genetic algorithm lineage demo — a GA population modeled as a DAG with
//! mirt-core.
//!
//! Each individual is a node (`PayloadNode<Genome>`), each link is
//! a parent → child relation weighted by the evaluation cost of the child,
//! and crossovers (two parents) create diamonds — so the lineage is a
//! `Graph<Dag>`, not a strict `Multitree`. The demo prints a deterministic
//! summary: counts, structural classification, mixing ancestors (LCA), the
//! maximal parallel evaluation pool (max antichain), the critical lineage
//! (longest weighted path), bottlenecks (immediate dominators) and hubs
//! (betweenness centrality).
//!
//! Usage:
//! ```text
//! cargo run --example ga_lineage --all-features
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)] // examples are allowed to unwrap/expect (F7, MR-4)

#[path = "demos/mod.rs"]
mod demos;

use demos::ga::{bottlenecks, critical_path, demo_lineage, hubs, mixing_ancestors, parallel_pool};

fn main() {
    let g = demo_lineage();

    println!("== GA lineage — Graph<Dag, PayloadNode<Genome>, f64> ==");
    println!("individuals:     {}", g.all_ids().len());
    println!("links:           {}", g.weights().len());
    println!("roots:           {:?}", g.root_ids());
    println!("classification:  {:?}", g.classify_constraints());
    println!();

    println!("== Mixing — lowest common ancestors ==");
    for (a, b) in [(6, 7), (3, 5), (8, 9)] {
        println!("lca({a}, {b}) = {:?}", mixing_ancestors(&g, a, b));
    }
    println!();

    let pool = parallel_pool(&g);
    println!("== Parallel evaluation pool — max antichain ==");
    println!("size: {} — individuals {:?}", pool.len(), pool);
    println!("valid antichain: {}", g.is_antichain(&pool));
    println!();

    println!("== Critical lineage — longest weighted path ==");
    match critical_path(&g) {
        Some((path, cost)) => println!("path: {path:?} — total evaluation cost: {cost:.2}"),
        None => println!("empty lineage — no critical path"),
    }
    println!();

    println!("== Bottlenecks — immediate dominators from the initial population ==");
    for (id, load) in bottlenecks(&g, 0).into_iter().take(3) {
        println!("individual {id}: immediately dominates {load} other(s)");
    }
    println!();

    println!("== Hubs — normalized betweenness centrality ==");
    for (id, score) in hubs(&g).into_iter().take(3) {
        println!("individual {id}: {score:.4}");
    }
}
