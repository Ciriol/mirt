//! Centrality benchmarks (lot P5): `harmonic_centrality` on a random
//!
//! Extrait de benches/bench.rs (refactor 2026-12-31) — noms de benchs inchangés.

use criterion::Criterion;
use mirt_core::Node;
use mirt_core::random::random_multitree;

/// Centrality benchmarks (lot P5): `harmonic_centrality` on a random
/// multitree n=1000, fixed seed — hot path probed for the bit-determinism
/// fix (sum order). Run:
/// `cargo bench --bench bench -- harmonic_centrality --save-baseline <name>`
/// then compare with `--baseline <name>`.
pub fn bench_centrality(c: &mut Criterion) {
    use std::sync::OnceLock;

    fn mt1000() -> &'static mirt_core::model::Graph<mirt_core::Multitree, Node, (), i64> {
        static G: OnceLock<mirt_core::model::Graph<mirt_core::Multitree, Node, (), i64>> =
            OnceLock::new();
        G.get_or_init(|| random_multitree::<i64>(1000, 0.02, 7))
    }

    c.bench_function("harmonic_centrality (n=1000 multitree)", |b| {
        b.iter(|| mt1000().harmonic_centrality())
    });
}
