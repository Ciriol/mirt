//! OneMax genetic algorithm lineage demo — the canonical GA benchmark
//! modeled as a DAG with mirt-core, using the Radiate-inspired construction
//! patterns (`GraphBuilder` + atomic transactions, v0.15.0).
//!
//! **OneMax**: maximize the number of 1-bits in a bitstring of length L=8.
//! Fitness = count of 1-bits. Optimum = all-ones (fitness = 8).
//!
//! Each individual is a node (`PayloadNode<OneMaxGenome>`), each link is
//! a parent → child relation weighted by the evaluation cost of the child,
//! and crossovers (two parents) create diamonds — so the lineage is a
//! `Graph<Dag>`, not a strict `Multitree`.
//!
//! Construction patterns demonstrated:
//! - `GraphBuilder` — declarative fail-closed batch construction of the
//!   initial population;
//! - `Graph::transaction()` — atomic crossover / mutation operators
//!   (clone-on-write, rollback on error).
//!
//! Usage:
//! ```text
//! cargo run --example onemax_lineage --all-features
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)] // examples are allowed to unwrap/expect (F7, MR-4)

#[path = "demos/mod.rs"]
mod demos;

use demos::onemax::{
    apply_crossover_tx, apply_mutation_tx, bottlenecks, critical_path, demo_lineage,
    fitness_progression, hubs, mixing_ancestors, parallel_pool,
};

fn main() {
    let mut g = demo_lineage();

    println!("== OneMax lineage — Graph<Dag, PayloadNode<OneMaxGenome>, f64> ==");
    println!("problem:        OneMax (L=8, maximize 1-bits, optimum=8)");
    println!("construction:   GraphBuilder (fail-closed batch) + transactions (atomic operators)");
    println!("individuals:    {}", g.all_ids().len());
    println!("links:          {}", g.weights().len());
    println!("roots:          {:?}", g.root_ids());
    println!("classification: {:?}", g.classify_constraints());
    println!();

    println!("== Population — bitstrings and fitness ==");
    for id in g.all_ids() {
        let genome = g.get(id).expect("node exists").payload();
        let marker = if genome.fitness == genome.max_fitness() && genome.max_fitness() > 0 {
            " ★ OPTIMUM"
        } else {
            ""
        };
        println!(
            "  {:2} [{}] fitness={}/{}{}",
            id,
            genome.display_bits(),
            genome.fitness,
            genome.max_fitness(),
            marker
        );
    }
    println!();

    println!("== Mixing — lowest common ancestors ==");
    for (a, b) in [(6, 7), (3, 5), (9, 10)] {
        println!("lca({a}, {b}) = {:?}", mixing_ancestors(&g, a, b));
    }
    println!();

    let pool = parallel_pool(&g);
    println!("== Parallel evaluation pool — max antichain ==");
    println!("size: {} — individuals {:?}", pool.len(), pool);
    println!("valid antichain: {}", g.is_antichain(&pool));
    println!();

    println!("== Critical lineage — longest weighted path (deepest descent) ==");
    match critical_path(&g) {
        Some((path, cost)) => {
            println!("path: {path:?} — total evaluation cost: {cost:.2}");
            println!("fitness progression along critical path:");
            for (id, bits, fitness) in fitness_progression(&g, &path) {
                println!("  {:2} [{}] fitness={}", id, bits, fitness);
            }
        }
        None => println!("empty lineage — no critical path"),
    }
    println!();

    println!("== Bottlenecks — immediate dominators from the root ==");
    for (id, load) in bottlenecks(&g, 0).into_iter().take(3) {
        println!("individual {id}: immediately dominates {load} other(s)");
    }
    println!();

    println!("== Hubs — normalized betweenness centrality ==");
    for (id, score) in hubs(&g).into_iter().take(3) {
        println!("individual {id}: {score:.4}");
    }
    println!();

    // ── Atomic transaction demo: evolve one more generation ──────────────
    println!("== Atomic evolution — Graph::transaction() (Radiate pattern) ==");
    println!("Applying crossover(9, 6) → child 11 as atomic transaction...");
    match apply_crossover_tx(&mut g, 9, 6, 11, 4) {
        Ok(fitness) => {
            let child = g.get(11).expect("child 11 exists").payload();
            println!(
                "  committed: child 11 [{}] fitness={} (parents: 9, 6 — diamond created)",
                child.display_bits(),
                fitness
            );
        }
        Err(e) => println!("  rolled back: {e}"),
    }
    println!("Applying mutation(11, bit=0) → child 12 as atomic transaction...");
    match apply_mutation_tx(&mut g, 11, 12, 0) {
        Ok(fitness) => {
            let child = g.get(12).expect("child 12 exists").payload();
            println!(
                "  committed: child 12 [{}] fitness={}",
                child.display_bits(),
                fitness
            );
        }
        Err(e) => println!("  rolled back: {e}"),
    }
    println!("Applying crossover with duplicate id 10 (should fail atomically)...");
    match apply_crossover_tx(&mut g, 9, 6, 10, 4) {
        Ok(_) => println!("  unexpected success"),
        Err(e) => println!("  rolled back (lineage unchanged): {e}"),
    }
    println!(
        "final state: {} individuals, {} links, valid={}",
        g.all_ids().len(),
        g.weights().len(),
        g.validate_global().is_ok()
    );
}
