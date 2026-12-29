//! Random multitree generation for tests, fuzzing and demos.
//!
//! Ref: Frieze & Pegden, "Multitrees in random graphs" (arXiv:2110.08876) —
//! neighbouring random model; here we sample a valid multitree directly by
//! rejection (each candidate link must pass [`crate::model::Graph::validate_new_link`]).
//!
//! **Fail-closed parameters** (finding F6, vault note 119): generated ids are
//! `1..=n` built with the **saturating** [`IndexType::from_usize`], and the
//! generation loop attempts O(n²) links. The [`try_random_multitree`] /
//! [`try_random_dag`] variants validate `n` against the id space of `Ix` and
//! `p` against a finite value strictly inside ]0, 1[ **before** generating
//! anything, and return [`RandomGenError`]; the infallible [`random_multitree`]
//! / [`random_dag`] wrappers panic with a readable message on invalid
//! parameters (documented contract violation). Previously such inputs
//! silently collapsed distinct nodes onto the saturated max id, effectively
//! hung (O(n²) loop), or returned wrong graphs (NaN → silently edgeless).
//! Generation stays O(n²): intended for tests, fuzzing and demos — keep `n`
//! modest.

use crate::constraints::{Dag, Multitree};
use crate::index::IndexType;
use crate::model::{Graph, Node};

/// xorshift64* PRNG (deterministic, no external dependency).
/// Shared with the community-detection algorithms (seeded shuffles).
pub(crate) struct Rng(u64);

impl Rng {
    /// Build a generator from `seed`.
    ///
    /// `0` is aliased to `1`: xorshift has a fixed point at `0` (an all-zero
    /// state would never leave it). Unlike the historical `seed | 1`
    /// remapping, distinct nonzero seeds now map to distinct states — seeds
    /// 42 and 43 no longer collide. Consequences: the sequences of **even**
    /// seeds change versus the historical mapping, and `0` remains aliased
    /// to `1` by design (an alias-free mapping of all `u64` values onto
    /// nonzero states is impossible without a fallible API — tracked as P1
    /// debt).
    pub(crate) fn new(seed: u64) -> Self {
        Self(if seed == 0 { 1 } else { seed })
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }

    /// Uniform float in [0, 1).
    fn f64(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// In-place Fisher–Yates shuffle (deterministic given the seed).
    pub(crate) fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = (self.next() % (i as u64 + 1)) as usize;
            v.swap(i, j);
        }
    }
}

/// Error returned by [`try_random_multitree`] and [`try_random_dag`]: invalid
/// generation parameters, refused fail-closed **before** any node or link is
/// generated (finding F6, vault note 119).
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum RandomGenError {
    /// `n` does not fit in the id space of `Ix`: generated ids are `1..=n`
    /// built with [`IndexType::from_usize`], which **saturates** at the
    /// type's max — a larger `n` would silently collapse distinct nodes onto
    /// the same id (`add_node` replaces) while the O(n²) generation loop
    /// effectively hangs.
    #[error(
        "node count {n} exceeds the id space of the index type (max id {max_id}): generated ids are 1..=n and from_usize saturates — pick a larger index type or a smaller n"
    )]
    NodeCountExceedsIndexSpace {
        /// Requested node count.
        n: usize,
        /// Largest node id representable by the index type.
        max_id: usize,
    },
    /// `p` is not a finite probability strictly inside ]0, 1[. NaN fails
    /// every comparison (`rng.f64() < NaN` is always false → silently
    /// edgeless graph), `p <= 0` never links anything, `p >= 1` (or +inf)
    /// attempts every pair (deterministic result, no randomness left).
    #[error(
        "invalid link probability {p}: expected a finite value strictly inside ]0, 1[ (NaN, infinities, <= 0 and >= 1 are refused)"
    )]
    InvalidProbability {
        /// The offending probability.
        p: f64,
    },
}

/// Fail-closed validation of the generation parameters, shared by
/// [`try_random_multitree`] and [`try_random_dag`]. Runs **before** any
/// generation.
fn validate_params<Ix: IndexType>(n: usize, p: f64) -> Result<(), RandomGenError> {
    // Ids are 1..=n built with `Ix::from_usize`, which saturates: `n` must
    // round-trip through from_usize/to_usize unchanged, otherwise distinct
    // nodes would collapse onto the saturated max id. Checking the largest
    // id (n) suffices: from_usize is monotonic non-decreasing.
    if Ix::from_usize(n).to_usize() != n {
        return Err(RandomGenError::NodeCountExceedsIndexSpace {
            n,
            max_id: Ix::from_usize(usize::MAX).to_usize(),
        });
    }
    // `!(p > 0.0 && p < 1.0)` rejects NaN (all comparisons against NaN are
    // false), ±infinity, p <= 0 and p >= 1 in one check.
    if !(p > 0.0 && p < 1.0) {
        return Err(RandomGenError::InvalidProbability { p });
    }
    Ok(())
}

/// Generates a random valid multitree with `n` nodes (ids 1..=n): for each
/// pair i < j, a link i -> j is attempted with probability `p` and kept only if
/// it preserves the multitree invariants (no cycle, no diamond).
///
/// Fail-closed parameters (F6, note 119): `n` must fit in the id space of
/// `Ix` and `p` must be finite and strictly inside ]0, 1[ — invalid
/// parameters are refused **before** any generation. Generation is O(n²)
/// link attempts: intended for tests, fuzzing and demos, keep `n` modest.
///
/// # Feature `unchecked`
///
/// With the `unchecked` cargo feature, the per-link constraint checks are
/// compiled out (see [`Graph::link`](crate::model::Graph::link)): the
/// generated graph is then **not guaranteed to be a valid multitree** — it
/// may contain diamonds. Same seed → same graph in both modes.
/// # Errors
///
/// Returns [`RandomGenError::NodeCountExceedsIndexSpace`] if `n` exceeds the
/// id space of `Ix`, [`RandomGenError::InvalidProbability`] if `p` is not a
/// finite value strictly inside ]0, 1[.
///
/// # Examples
///
/// ```
/// use mirt_core::random::{RandomGenError, try_random_multitree};
///
/// let g = try_random_multitree::<i64>(10, 0.3, 42).unwrap();
/// assert_eq!(g.all_ids().len(), 10);
/// // Paramètres invalides refusés avant toute génération :
/// assert!(matches!(
///     try_random_multitree::<u16>(70_000, 0.5, 42),
///     Err(RandomGenError::NodeCountExceedsIndexSpace { .. })
/// ));
/// assert!(matches!(
///     try_random_multitree::<i64>(10, f64::NAN, 42),
///     Err(RandomGenError::InvalidProbability { .. })
/// ));
/// ```
pub fn try_random_multitree<Ix: IndexType>(
    n: usize,
    p: f64,
    seed: u64,
) -> Result<Graph<Multitree, Node<Ix>, (), Ix>, RandomGenError> {
    validate_params::<Ix>(n, p)?;
    Ok(generate_multitree(n, p, seed))
}

/// Infallible convenience wrapper around [`try_random_multitree`]: identical
/// generation for valid parameters (same seed → same graph). See
/// [`try_random_multitree`] for the `unchecked` feature note.
///
/// # Panics
///
/// Panics with a readable message if the parameters are invalid (see
/// [`try_random_multitree`]) — a documented contract violation. Previously
/// invalid parameters silently collapsed node ids, effectively hung, or
/// returned wrong graphs; use [`try_random_multitree`] to handle the error
/// instead of panicking.
///
/// ```should_panic
/// use mirt_core::random::random_multitree;
/// // n = 70 000 dépasse l'espace d'adressage u16 (max 65 535) :
/// random_multitree::<u16>(70_000, 0.5, 42);
/// ```
pub fn random_multitree<Ix: IndexType>(
    n: usize,
    p: f64,
    seed: u64,
) -> Graph<Multitree, Node<Ix>, (), Ix> {
    match try_random_multitree(n, p, seed) {
        Ok(g) => g,
        Err(e) => panic!(
            "mirt random: invalid generation parameters ({e}); use try_random_multitree() to handle the error instead of panicking"
        ),
    }
}

/// Generation body for [`try_random_multitree`] — parameters already
/// validated by [`validate_params`].
fn generate_multitree<Ix: IndexType>(
    n: usize,
    p: f64,
    seed: u64,
) -> Graph<Multitree, Node<Ix>, (), Ix> {
    let mut g: Graph<Multitree, Node<Ix>, (), Ix> = Graph::new();
    for i in 1..=n {
        g.add_node(Node::new(Ix::from_usize(i), format!("n{i}")));
    }
    let mut rng = Rng::new(seed);
    for i in 1..=n {
        for j in (i + 1)..=n {
            if rng.f64() < p {
                let _ = g.link(Ix::from_usize(i), Ix::from_usize(j));
            }
        }
    }
    g
}

/// Generates a random DAG with `n` nodes (ids 1..=n) under [`Dag`]
/// constraints: each pair i < j gets a link i -> j with probability `p`.
/// Edges only go from lower to higher ids, so the result is acyclic by
/// construction; diamonds are allowed (unlike [`random_multitree`]).
///
/// Fail-closed parameters (F6, note 119): same contract as
/// [`try_random_multitree`] — `n` must fit in the id space of `Ix` and `p`
/// must be finite and strictly inside ]0, 1[, refused **before** any
/// generation. Generation is O(n²) link attempts.
///
/// # Feature `unchecked`
///
/// With the `unchecked` cargo feature, the per-link constraint checks are
/// compiled out (see [`Graph::link`](crate::model::Graph::link)). This does
/// not affect validity here: links only go from lower to higher ids, so the
/// result stays acyclic with or without the feature. Same seed → same graph
/// in both modes.
/// # Errors
///
/// Returns [`RandomGenError::NodeCountExceedsIndexSpace`] if `n` exceeds the
/// id space of `Ix`, [`RandomGenError::InvalidProbability`] if `p` is not a
/// finite value strictly inside ]0, 1[.
pub fn try_random_dag<Ix: IndexType>(
    n: usize,
    p: f64,
    seed: u64,
) -> Result<Graph<Dag, Node<Ix>, (), Ix>, RandomGenError> {
    validate_params::<Ix>(n, p)?;
    Ok(generate_dag(n, p, seed))
}

/// Infallible convenience wrapper around [`try_random_dag`]: identical
/// generation for valid parameters (same seed → same graph). See
/// [`try_random_dag`] for the `unchecked` feature note.
///
/// # Panics
///
/// Panics with a readable message if the parameters are invalid (see
/// [`try_random_dag`]) — a documented contract violation. Previously invalid
/// parameters silently collapsed node ids, effectively hung, or returned
/// wrong graphs; use [`try_random_dag`] to handle the error instead of
/// panicking.
pub fn random_dag<Ix: IndexType>(n: usize, p: f64, seed: u64) -> Graph<Dag, Node<Ix>, (), Ix> {
    match try_random_dag(n, p, seed) {
        Ok(g) => g,
        Err(e) => panic!(
            "mirt random: invalid generation parameters ({e}); use try_random_dag() to handle the error instead of panicking"
        ),
    }
}

/// Generation body for [`try_random_dag`] — parameters already validated by
/// [`validate_params`].
fn generate_dag<Ix: IndexType>(n: usize, p: f64, seed: u64) -> Graph<Dag, Node<Ix>, (), Ix> {
    let mut g: Graph<Dag, Node<Ix>, (), Ix> = Graph::new();
    for i in 1..=n {
        g.add_node(Node::new(Ix::from_usize(i), format!("n{i}")));
    }
    let mut rng = Rng::new(seed);
    for i in 1..=n {
        for j in (i + 1)..=n {
            if rng.f64() < p {
                // i < j: can never create a cycle, so link() always succeeds
                let _ = g.link(Ix::from_usize(i), Ix::from_usize(j));
            }
        }
    }
    g
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    #[cfg(not(feature = "unchecked"))]
    fn generated_graph_is_a_valid_multitree() {
        for seed in (0..=20u64).chain([42, 43]) {
            let g = random_multitree::<i64>(30, 0.15, seed);
            assert!(
                g.check_invariants().is_empty(),
                "seed {seed}: {:?}",
                g.check_invariants()
            );
            assert_eq!(g.topological_order().len(), 30);
        }
    }

    #[test]
    fn generator_is_deterministic() {
        let a = random_multitree::<i64>(10, 0.3, 42);
        let b = random_multitree::<i64>(10, 0.3, 42);
        assert_eq!(a.topological_order(), b.topological_order());
        assert_eq!(a.check_invariants(), b.check_invariants());
    }

    /// The historical `seed | 1` remapping collided every even/odd pair
    /// (42 and 43 both became 43): distinct nonzero seeds must now map to
    /// distinct generator states.
    #[test]
    fn distinct_nonzero_seeds_map_to_distinct_states() {
        for (a, b) in [(2u64, 3u64), (42, 43), (100, 101)] {
            assert_ne!(Rng::new(a).0, Rng::new(b).0, "seeds {a} and {b} collided");
        }
    }

    /// Documented contract: `0` is aliased to `1` (xorshift fixed point at
    /// 0); an alias-free mapping of all `u64` onto nonzero states is
    /// impossible without a fallible API (P1 debt).
    #[test]
    fn zero_seed_is_aliased_to_one() {
        assert_eq!(Rng::new(0).0, 1);
        assert_eq!(Rng::new(0).0, Rng::new(1).0);
    }

    #[test]
    fn generated_dag_is_acyclic_and_deterministic() {
        for seed in (0..=20u64).chain([42, 43]) {
            let d = random_dag::<i64>(30, 0.15, seed);
            assert!(!d.has_back_edge(), "seed {seed}: cycle in random DAG");
            assert_eq!(d.topological_order().len(), 30);
        }
        let a = random_dag::<i64>(10, 0.3, 42);
        let b = random_dag::<i64>(10, 0.3, 42);
        assert_eq!(a.topological_order(), b.topological_order());
        assert_eq!(a.canonical_hash(), b.canonical_hash());
    }

    // ------------------------------------------------------------------
    // MR-3 (F6) — validation fail-closed des paramètres de génération
    // ------------------------------------------------------------------

    #[test]
    fn validate_params_n_vs_index_space() {
        // ids 1..=n via from_usize saturant : n doit faire l'aller-retour
        // from_usize/to_usize inchangé, sinon les nœuds collapsent sur l'id
        // max saturé.
        assert!(validate_params::<u16>(0, 0.5).is_ok());
        assert!(validate_params::<u16>(1, 0.5).is_ok());
        assert!(validate_params::<u16>(65_535, 0.5).is_ok()); // max id u16
        assert_eq!(
            validate_params::<u16>(65_536, 0.5),
            Err(RandomGenError::NodeCountExceedsIndexSpace {
                n: 65_536,
                max_id: 65_535
            })
        );
        assert_eq!(
            validate_params::<u16>(70_000, 0.5),
            Err(RandomGenError::NodeCountExceedsIndexSpace {
                n: 70_000,
                max_id: 65_535
            })
        );
        assert!(validate_params::<i64>(1_000_000, 0.5).is_ok());
        #[cfg(target_pointer_width = "64")]
        {
            // i64 : from_usize sature à i64::MAX au-delà
            assert!(validate_params::<i64>(i64::MAX as usize, 0.5).is_ok());
            assert_eq!(
                validate_params::<i64>((i64::MAX as usize) + 1, 0.5),
                Err(RandomGenError::NodeCountExceedsIndexSpace {
                    n: (i64::MAX as usize) + 1,
                    max_id: i64::MAX as usize
                })
            );
        }
        // n est validé avant p : les deux invalides → erreur de n d'abord
        assert!(matches!(
            validate_params::<u16>(70_000, f64::NAN),
            Err(RandomGenError::NodeCountExceedsIndexSpace { .. })
        ));
    }

    #[test]
    fn validate_params_probability_strictly_inside_open_interval() {
        // NaN != NaN : matches! partout (pas d'assert_eq sur le champ f64)
        for p in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.5,
            0.0,
            1.0,
            2.0,
        ] {
            assert!(
                matches!(
                    validate_params::<i64>(10, p),
                    Err(RandomGenError::InvalidProbability { .. })
                ),
                "p={p} devrait être refusé"
            );
        }
        for p in [0.001, 0.5, 0.999] {
            assert!(
                validate_params::<i64>(10, p).is_ok(),
                "p={p} devrait être accepté"
            );
        }
    }

    #[test]
    fn try_variants_refuse_before_generating() {
        // Le refus a lieu AVANT toute génération : retour immédiat, même pour
        // des n qui feraient hang la boucle O(n²) pré-fix.
        assert!(matches!(
            try_random_multitree::<u16>(70_000, 0.5, 42),
            Err(RandomGenError::NodeCountExceedsIndexSpace {
                n: 70_000,
                max_id: 65_535
            })
        ));
        assert!(matches!(
            try_random_dag::<u16>(70_000, 0.5, 42),
            Err(RandomGenError::NodeCountExceedsIndexSpace { .. })
        ));
        assert!(matches!(
            try_random_multitree::<i64>(10, f64::NAN, 42),
            Err(RandomGenError::InvalidProbability { .. })
        ));
        assert!(matches!(
            try_random_dag::<i64>(10, 1.0, 42),
            Err(RandomGenError::InvalidProbability { .. })
        ));
        // n = 0 → graphe vide valide (aucune paire à tenter)
        let empty = try_random_multitree::<i64>(0, 0.5, 42).unwrap();
        assert!(empty.all_ids().is_empty());
        let empty_d = try_random_dag::<i64>(0, 0.5, 42).unwrap();
        assert!(empty_d.all_ids().is_empty());
    }

    #[test]
    fn try_variants_match_infallible_wrappers_on_valid_params() {
        // canonical_hash est une boucle de raffinement bornée : sûre même sur
        // un graphe cyclique (possible sous la feature `unchecked`).
        let t = try_random_multitree::<i64>(30, 0.15, 42).unwrap();
        let w = random_multitree::<i64>(30, 0.15, 42);
        assert_eq!(t.canonical_hash(), w.canonical_hash());
        assert_eq!(t.all_ids(), w.all_ids());

        let td = try_random_dag::<i64>(30, 0.15, 42).unwrap();
        let wd = random_dag::<i64>(30, 0.15, 42);
        assert_eq!(td.canonical_hash(), wd.canonical_hash());
        assert_eq!(td.all_ids(), wd.all_ids());
    }
}
