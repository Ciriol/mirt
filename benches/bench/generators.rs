//! Bench domain: generators
//!
//! Extrait de benches/bench.rs (refactor 2026-12-31) — noms de benchs inchangés.

use criterion::Criterion;
use mirt_core::random::{random_dag, random_multitree};

pub fn bench_generators(c: &mut Criterion) {
    c.bench_function("random_multitree (n=1000, p=0.02)", |b| {
        b.iter(|| random_multitree::<i64>(1000, 0.02, 42))
    });
    c.bench_function("random_dag (n=1000, p=0.05)", |b| {
        b.iter(|| random_dag::<i64>(1000, 0.05, 42))
    });
}
