//! Série hash multi-tailles (port 2026-12-31 de l'ancien lot `wl-bench-series`,
//! adapté à l'API adjacence A2 et au layout modulaire `benches/bench/`).
//!
//! Pour n ∈ {100, 500, 1000, 2000} et p ∈ {0.02, 0.1} : `canonical_hash`,
//! `canonical_hash_fast` et `dfs_sequence_hash` sur `random_multitree`
//! (graine fixe 7), plus `canonical_hash` sur `random_dag` (mêmes n/p,
//! graine 7). Graphes en cache partagé (`crate::common`), générés hors du
//! chronomètre. Exécution par filtre, ex. :
//!   cargo bench --bench bench -- "multitree n=500"

use criterion::Criterion;

use crate::common::{cached_dag, cached_mt};

/// Série hash multi-tailles : 4 tailles × 2 densités × (3 hash multitree
/// + 1 hash DAG) = 32 benchs.
pub fn bench_hash_series(c: &mut Criterion) {
    for &n in &[100usize, 500, 1000, 2000] {
        for &p in &[0.02f64, 0.1] {
            let g = cached_mt(n, p, 7);
            c.bench_function(&format!("canonical_hash (multitree n={n} p={p})"), |b| {
                b.iter(|| g.canonical_hash())
            });
            c.bench_function(
                &format!("canonical_hash_fast (multitree n={n} p={p})"),
                |b| b.iter(|| g.canonical_hash_fast()),
            );
            c.bench_function(&format!("dfs_sequence_hash (multitree n={n} p={p})"), |b| {
                b.iter(|| g.dfs_sequence_hash())
            });
            let d = cached_dag(n, p, 7);
            c.bench_function(&format!("canonical_hash (dag n={n} p={p})"), |b| {
                b.iter(|| d.canonical_hash())
            });
        }
    }
}
