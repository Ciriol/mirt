//! Random multitree generation for tests, fuzzing and demos.
//!
//! Ref: Frieze & Pegden, "Multitrees in random graphs" (arXiv:2110.08876) —
//! neighbouring random model; here we sample a valid multitree directly by
//! rejection (each candidate link must pass [`crate::model::Graph::validate_new_link`]).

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

/// Generates a random valid multitree with `n` nodes (ids 1..=n): for each
/// pair i < j, a link i -> j is attempted with probability `p` and kept only if
/// it preserves the multitree invariants (no cycle, no diamond).
pub fn random_multitree<Ix: IndexType>(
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
pub fn random_dag<Ix: IndexType>(n: usize, p: f64, seed: u64) -> Graph<Dag, Node<Ix>, (), Ix> {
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
#[allow(clippy::unwrap_used)]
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
}
