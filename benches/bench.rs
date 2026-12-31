//! Benchmarks Criterion pour les algorithmes clés de mirt-core.
//! Lancer : `cargo bench`
//!
//! Layout (refactor 2026-12-31, calqué sur `src/model/`) : ce fichier est le
//! **registre unique** de la cible criterion `bench` ; chaque domaine vit dans
//! `benches/bench/<domaine>.rs`, inclus via `#[path]`. Les fichiers `.rs` à la
//! racine de `benches/` seraient sinon auto-découverts par cargo comme des
//! cibles de bench parasites — la sous-directory `benches/bench/` évite cela
//! et préserve une cible criterion unique. **Les noms de benchs criterion et
//! leur ordre d'enregistrement sont inchangés** (vérifié : liste identique
//! avant/après, 59/59 exécutions en mode test).
#![allow(missing_docs)] // criterion_main! génère un main sans doc
#![allow(clippy::expect_used)] // dev code (benches/examples): expect allowed — F7, MR-4

use criterion::{criterion_group, criterion_main};

#[path = "bench/algos.rs"]
mod algos;
#[path = "bench/builder.rs"]
mod builder;
#[path = "bench/centrality.rs"]
mod centrality;
#[path = "bench/closure_baseline.rs"]
mod closure_baseline;
#[path = "bench/common.rs"]
mod common;
#[path = "bench/generators.rs"]
mod generators;
#[path = "bench/hash_series.rs"]
mod hash_series;
#[path = "bench/hot_paths.rs"]
mod hot_paths;
#[path = "bench/link_validation.rs"]
mod link_validation;
#[path = "bench/new_ops.rs"]
mod new_ops;
#[path = "bench/payload_update.rs"]
mod payload_update;
#[path = "bench/queries.rs"]
mod queries;
#[path = "bench/serialization.rs"]
mod serialization;
#[path = "bench/structure.rs"]
mod structure;
#[path = "bench/transaction.rs"]
mod transaction;
#[path = "bench/v09_v010.rs"]
mod v09_v010;

criterion_group!(
    benches,
    link_validation::bench_link_validation,
    queries::bench_queries,
    structure::bench_structure,
    generators::bench_generators,
    centrality::bench_centrality,
    new_ops::bench_new_ops,
    algos::bench_algos,
    v09_v010::bench_v09_v010,
    serialization::bench_serialization,
    closure_baseline::bench_closure_baseline,
    builder::bench_builder,
    transaction::bench_transaction,
    payload_update::bench_payload_update,
    hash_series::bench_hash_series,
    hot_paths::bench_hot_paths
);
criterion_main!(benches);
