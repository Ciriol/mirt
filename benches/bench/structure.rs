//! Bench domain: structure
//!
//! Extrait de benches/bench.rs (refactor 2026-12-31) — noms de benchs inchangés.

use criterion::Criterion;
use mirt_core::Node;
use mirt_core::random::random_multitree;

pub fn bench_structure(c: &mut Criterion) {
    let g = random_multitree::<i64>(1000, 0.02, 7);
    c.bench_function("canonical_hash (n=1000)", |b| b.iter(|| g.canonical_hash()));
    c.bench_function("canonical_hash_fast (n=1000)", |b| {
        b.iter(|| g.canonical_hash_fast())
    });
    c.bench_function("dfs_sequence_hash (n=1000)", |b| {
        b.iter(|| g.dfs_sequence_hash())
    });
    c.bench_function("transitive_reduction (n=1000)", |b| {
        b.iter(|| g.transitive_reduction())
    });
    c.bench_function("check_invariants (n=1000)", |b| {
        b.iter(|| g.check_invariants())
    });
    c.bench_function("clone graph (n=1000)", |b| b.iter(|| g.clone()));
    let small = random_multitree(100, 0.05, 7);
    // second graph on a disjoint id range (chain), so melding stays diamond-free
    let mut small2 = mirt_core::model::Graph::new();
    for i in 1001..=1100 {
        small2.add_node(Node::new(i, format!("c{i}")));
        if i > 1001 {
            small2.link(i - 1, i).expect("chain link ok");
        }
    }
    c.bench_function("meld (n=100 + n=100)", |b| {
        b.iter(|| {
            let mut c = small.clone();
            c.meld(&small2).expect("meld ok");
            c
        })
    });
}
