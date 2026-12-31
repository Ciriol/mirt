//! Bench domain: queries
//!
//! Extrait de benches/bench.rs (refactor 2026-12-31) — noms de benchs inchangés.

use criterion::Criterion;
use mirt_core::random::random_multitree;

pub fn bench_queries(c: &mut Criterion) {
    let g = random_multitree::<i64>(1000, 0.02, 7);
    let ids = g.all_ids();
    let x = ids[10];
    let y = ids[900];
    c.bench_function("paths_between (n=1000)", |b| {
        b.iter(|| g.paths_between(x, y))
    });
    c.bench_function("lowest_common_ancestor (n=1000)", |b| {
        b.iter(|| g.lowest_common_ancestor(x, y))
    });
    c.bench_function("lowest_common_ancestors (n=1000)", |b| {
        b.iter(|| g.lowest_common_ancestors(x, y))
    });
    c.bench_function("is_ancestor (n=1000)", |b| b.iter(|| g.is_ancestor(x, y)));
    c.bench_function("depth (n=1000)", |b| b.iter(|| g.depth(x)));
}
