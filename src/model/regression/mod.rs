//! Tests de régression transverses à `model`.
//! Un fichier par module : ce hub ne contient que les déclarations.

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod lot_b_regression_tests;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod p1_fallible_variant_tests;

// Gated `not(unchecked)` (pattern maison, ex. modules de tests de
// validation aux alentours) : le domaine de contrat sondé suppose la
// construction **validée** — `random_multitree` est sans diamant par
// construction parce que chaque arête passe par `check_link`, et
// `link(3, 1)` refuse le cycle — or sous la feature `unchecked`,
// `link_weighted` saute justement `check_link` (CI `--all-features` :
// précondition « diamant présent » et fixture (d) en échec, corrigé
// 2026-12-29). La sonde tourne en config défaut et features cochées.
// (Commentaire simple `//` et non `///` : le module porte déjà des docs
// internes `//!`, un doc externe déclencherait clippy::mixed_attributes_style.)
#[cfg(all(test, not(feature = "unchecked")))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod lot_diamond_agree_tests;

/// Moved from tests/model.rs and tests/p0_algo_panics.rs (chantier A2,
/// arbitrage #5): incoherent fixtures (dangling child / hand-edited cycle)
/// need the crate-internal raw adjacency bypass `adj_mut_raw`. The tests
/// still call the same public API they originally tested.
#[cfg(all(test, not(feature = "unchecked")))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod a2_migrated_fixture_tests;

/// Moved from tests/p0_weight_integrity.rs and tests/transaction.rs
/// (chantier A2, arbitrage #5): the incoherent fixtures (weightless or
/// dangling links) need the crate-internal raw adjacency bypass
/// `adj_mut_raw` — the public API validates every link and always stores a
/// weight. The tests still call the same public API they originally tested.
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod p0_weight_integrity_tests;
