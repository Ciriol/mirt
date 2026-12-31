//! Bench domain: link_validation
//!
//! Extrait de benches/bench.rs (refactor 2026-12-31) — noms de benchs inchangés.

use criterion::Criterion;
use mirt_core::Node;
use mirt_core::random::random_multitree;

pub fn bench_link_validation(c: &mut Criterion) {
    let mut g = random_multitree(500, 0.05, 42);
    for i in 501..=600 {
        g.add_node(Node::new(i, format!("extra{i}")));
    }
    c.bench_function("validate_new_link (n=600, p=0.05)", |b| {
        b.iter(|| g.validate_new_link(1, 600))
    });
}
