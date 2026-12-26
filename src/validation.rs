//! Global (whole-graph) validation: structured errors and the structural
//! checks shared by every constraint set.
//!
//! [`Graph::validate_global`](crate::model::Graph::validate_global) runs the
//! structural checks below (in this order) and then delegates to the
//! constraint set's [`crate::constraints::GlobalConstraints`] implementation:
//!
//! 1. **Node storage**: the storage key matches the payload id, and adjacency
//!    lists reference existing nodes;
//! 2. **Adjacency**: no self-loop, no duplicate link, and every `u -> v` link
//!    has its reciprocal backlink (`v` lists `u` as parent, and vice versa);
//! 3. **Weights**: every weight entry matches an existing link;
//! 4. **Acyclicity**: iterative DFS over all components (including rootless
//!    ones), with a witness node on the cycle.
//!
//! The checks never panic on incoherent input (e.g. deserialized without
//! validation) and do **not** touch the incremental closure (phase-0
//! decision: dormant by default, explicit `rebuild_closure()` opt-in); the
//! future `GraphBuilder` will apply the closure policy at `build()` time.

use std::collections::HashSet;

use crate::constraints::Constraints;
use crate::index::IndexType;
use crate::model::{Graph, NodeData};

/// Structured error returned by
/// [`Graph::validate_global`](crate::model::Graph::validate_global): the
/// **first** violation found, with a witness when possible. Alternative to
/// [`Graph::check_invariants`](crate::model::Graph::check_invariants), which
/// returns `Vec<String>` and stays unchanged.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ValidationError<Ix: IndexType = i64> {
    /// A node's storage key differs from its payload id.
    #[error("node stored under key {key} but its payload id is {id}")]
    NodeIdMismatch {
        /// Storage key in the node map.
        key: Ix,
        /// Id reported by the payload itself.
        id: Ix,
    },
    /// A self-loop `u -> u`.
    #[error("self-loop on node {0}")]
    SelfLoop(Ix),
    /// The same link listed twice in an adjacency list.
    #[error("duplicate link {from} -> {to}")]
    DuplicateLink {
        /// Link origin.
        from: Ix,
        /// Link destination.
        to: Ix,
    },
    /// An adjacency list or a declared link references a node that does not
    /// exist (`from -> to` identifies the reference).
    #[error("reference {from} -> {to} mentions an unknown node")]
    DanglingLink {
        /// Node holding the dangling reference.
        from: Ix,
        /// Unknown referenced id.
        to: Ix,
    },
    /// A link present on one side only: the reciprocal parent/child
    /// backlink is missing.
    #[error("asymmetric link {from} -> {to}: reciprocal backlink missing")]
    AsymmetricLink {
        /// Link origin.
        from: Ix,
        /// Link destination.
        to: Ix,
    },
    /// A weight entry whose endpoints are unknown or whose link is absent
    /// from the adjacency lists.
    #[error("orphan weight on {from} -> {to}")]
    OrphanWeight {
        /// Weight origin.
        from: Ix,
        /// Weight destination.
        to: Ix,
    },
    /// A directed cycle; `witness` is a node on the cycle.
    #[error("cycle detected (witness node {witness})")]
    Cycle {
        /// A node on the detected cycle.
        witness: Ix,
    },
    /// Two distinct directed paths from `from` to `to` (multitree
    /// invariant, checked under [`crate::constraints::Multitree`] only).
    #[error("diamond detected: two distinct paths from {from} to {to}")]
    Diamond {
        /// Common ancestor of the two paths.
        from: Ix,
        /// Node reached by both paths.
        to: Ix,
    },
    /// Violation of an opt-in domain rule (e.g. [`crate::constraints::DateRooted`]).
    #[error("domain rule violated: {rule} (node {node})")]
    DomainRule {
        /// Human-readable name of the violated rule.
        rule: &'static str,
        /// Node violating the rule.
        node: Ix,
    },
}

/// Structural coherence checks shared by every constraint set (steps 1 to 3
/// documented at module level): node storage, adjacency and weight entries.
/// Acyclicity and constraint-specific rules are deliberately left to
/// [`validate_structure`] and [`crate::constraints::GlobalConstraints`].
/// Expected O(V log V + E log E), with sorted ids/keys keeping the reported
/// witness deterministic. Returns the first violation found.
pub(crate) fn validate_coherence<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
    g: &Graph<C, N, E, Ix>,
) -> Result<(), ValidationError<Ix>> {
    let ids = g.all_ids(); // sorted: deterministic witnesses

    // Step 1 — node storage: key == payload id, adjacency references
    // existing nodes.
    for &id in &ids {
        let Some(n) = g.get(id) else { continue };
        if n.id() != id {
            return Err(ValidationError::NodeIdMismatch {
                key: id,
                id: n.id(),
            });
        }
        for &c in n.children() {
            if !g.nodes().contains_key(&c) {
                return Err(ValidationError::DanglingLink { from: id, to: c });
            }
        }
        for &p in n.parents() {
            if !g.nodes().contains_key(&p) {
                return Err(ValidationError::DanglingLink { from: id, to: p });
            }
        }
    }

    // Step 2 — adjacency: no self-loop, no duplicate, reciprocal backlinks.
    // Edge sets are built once from both sides, then cross-checked in
    // expected O(V + E).
    let mut child_edges: HashSet<(Ix, Ix)> = HashSet::new();
    let mut parent_edges: HashSet<(Ix, Ix)> = HashSet::new();
    for &id in &ids {
        let Some(n) = g.get(id) else { continue };
        let mut seen: HashSet<Ix> = HashSet::new();
        for &c in n.children() {
            if c == id {
                return Err(ValidationError::SelfLoop(id));
            }
            if !seen.insert(c) {
                return Err(ValidationError::DuplicateLink { from: id, to: c });
            }
            child_edges.insert((id, c));
        }
        let mut seen_p: HashSet<Ix> = HashSet::new();
        for &p in n.parents() {
            if p == id {
                return Err(ValidationError::SelfLoop(id));
            }
            if !seen_p.insert(p) {
                return Err(ValidationError::DuplicateLink { from: p, to: id });
            }
            parent_edges.insert((p, id));
        }
    }
    for &id in &ids {
        let Some(n) = g.get(id) else { continue };
        for &c in n.children() {
            if !parent_edges.contains(&(id, c)) {
                return Err(ValidationError::AsymmetricLink { from: id, to: c });
            }
        }
        for &p in n.parents() {
            if !child_edges.contains(&(p, id)) {
                return Err(ValidationError::AsymmetricLink { from: p, to: id });
            }
        }
    }

    // Step 3 — weights: every entry matches an existing link. Keys are
    // sorted so the reported orphan is deterministic.
    let mut weight_keys: Vec<(Ix, Ix)> = g.weights().keys().copied().collect();
    weight_keys.sort_unstable();
    for (o, d) in weight_keys {
        if !child_edges.contains(&(o, d)) {
            return Err(ValidationError::OrphanWeight { from: o, to: d });
        }
    }

    Ok(())
}

/// Full structural validation: coherence checks followed by acyclicity.
/// Expected O(V log V + E log E), with sorted ids/starts keeping the reported
/// witness deterministic. Returns the first violation found.
pub(crate) fn validate_structure<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
    g: &Graph<C, N, E, Ix>,
) -> Result<(), ValidationError<Ix>> {
    validate_coherence(g)?;

    // Step 4 — acyclicity: iterative DFS over all components, with witness.
    if let Some(witness) = g.find_cycle() {
        return Err(ValidationError::Cycle { witness });
    }

    Ok(())
}

/// First incoherence that [`Graph::compact_ids`](crate::model::Graph::compact_ids)
/// would silently drop: a dangling adjacency reference or a weight with an
/// unknown endpoint. Used by
/// [`Graph::try_compact_ids`](crate::model::Graph::try_compact_ids) to refuse
/// instead of drop. Deterministic order (sorted ids, sorted weight keys).
pub(crate) fn first_dropped_by_compact_ids<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
    g: &Graph<C, N, E, Ix>,
) -> Option<ValidationError<Ix>> {
    for &id in &g.all_ids() {
        let Some(n) = g.get(id) else { continue };
        for &c in n.children() {
            if !g.nodes().contains_key(&c) {
                return Some(ValidationError::DanglingLink { from: id, to: c });
            }
        }
        for &p in n.parents() {
            if !g.nodes().contains_key(&p) {
                return Some(ValidationError::DanglingLink { from: id, to: p });
            }
        }
    }
    let mut weight_keys: Vec<(Ix, Ix)> = g.weights().keys().copied().collect();
    weight_keys.sort_unstable();
    for (o, d) in weight_keys {
        if !g.nodes().contains_key(&o) || !g.nodes().contains_key(&d) {
            return Some(ValidationError::OrphanWeight { from: o, to: d });
        }
    }
    None
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    //! Unit tests for the structural checks, built through the public API
    //! plus the documented `get_mut` bypass (the same way incoherent graphs
    //! arise in practice: hand edits, unvalidated imports).
    use super::*;
    use crate::constraints::Dag;
    use crate::model::Node;

    fn dag_with(ids: &[i64]) -> Graph<Dag> {
        let mut g: Graph<Dag> = Graph::new();
        for &id in ids {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g
    }

    #[test]
    fn empty_and_healthy_graphs_pass() {
        let g: Graph<Dag> = Graph::new();
        assert_eq!(validate_structure(&g), Ok(()));

        let mut g = dag_with(&[1, 2, 3]);
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        assert_eq!(validate_structure(&g), Ok(()));
    }

    #[test]
    fn node_id_mismatch_is_detected() {
        let mut g = dag_with(&[1, 2]);
        g.link(1, 2).unwrap();
        g.get_mut(1).unwrap().set_id(99);
        assert_eq!(
            validate_structure(&g),
            Err(ValidationError::NodeIdMismatch { key: 1, id: 99 })
        );
    }

    #[test]
    fn self_loop_is_detected() {
        let mut g = dag_with(&[1]);
        g.get_mut(1).unwrap().add_child(1);
        assert_eq!(validate_structure(&g), Err(ValidationError::SelfLoop(1)));
    }

    #[test]
    fn duplicate_link_is_detected() {
        let mut g = dag_with(&[1, 2]);
        g.link(1, 2).unwrap();
        g.get_mut(1).unwrap().add_child(2);
        assert_eq!(
            validate_structure(&g),
            Err(ValidationError::DuplicateLink { from: 1, to: 2 })
        );
    }

    #[test]
    fn dangling_reference_is_detected() {
        let mut g = dag_with(&[1]);
        g.get_mut(1).unwrap().add_child(99);
        assert_eq!(
            validate_structure(&g),
            Err(ValidationError::DanglingLink { from: 1, to: 99 })
        );
    }

    #[test]
    fn asymmetric_link_is_detected_in_both_directions() {
        // Child side without the parent backlink.
        let mut g = dag_with(&[1, 2]);
        g.get_mut(1).unwrap().add_child(2);
        assert_eq!(
            validate_structure(&g),
            Err(ValidationError::AsymmetricLink { from: 1, to: 2 })
        );
        // Parent side without the child backlink.
        let mut g = dag_with(&[1, 2]);
        g.get_mut(2).unwrap().add_parent(1);
        assert_eq!(
            validate_structure(&g),
            Err(ValidationError::AsymmetricLink { from: 1, to: 2 })
        );
    }

    #[test]
    fn orphan_weight_is_detected() {
        let mut g: Graph<Dag, Node, f64> = Graph::new();
        g.add_node(Node::new(1, "n1"));
        g.add_node(Node::new(2, "n2"));
        g.link_weighted(1, 2, 3.5).unwrap();
        // Remove the link from both adjacency sides (documented get_mut
        // bypass): the weight entry is left orphaned.
        g.get_mut(1).unwrap().remove_child(2);
        g.get_mut(2).unwrap().remove_parent(1);
        assert_eq!(
            validate_structure(&g),
            Err(ValidationError::OrphanWeight { from: 1, to: 2 })
        );
    }

    #[test]
    fn cycle_is_detected_with_witness_on_the_cycle() {
        let mut g = dag_with(&[1, 2, 3]);
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();
        // Close the cycle 1 -> 2 -> 3 -> 1 through the get_mut bypass.
        g.get_mut(3).unwrap().add_child(1);
        g.get_mut(1).unwrap().add_parent(3);
        match validate_structure(&g) {
            Err(ValidationError::Cycle { witness }) => {
                assert!([1, 2, 3].contains(&witness), "witness {witness}")
            }
            other => panic!("expected Cycle, got {other:?}"),
        }
    }

    #[test]
    fn cycle_in_rootless_disconnected_component_is_detected() {
        let mut g = dag_with(&[1, 2, 3]);
        // Node 1 stays isolated; 2 <-> 3 form a rootless 2-cycle.
        g.get_mut(2).unwrap().add_child(3);
        g.get_mut(3).unwrap().add_parent(2);
        g.get_mut(3).unwrap().add_child(2);
        g.get_mut(2).unwrap().add_parent(3);
        assert!(matches!(
            validate_structure(&g),
            Err(ValidationError::Cycle { .. })
        ));
    }

    #[test]
    fn deep_chain_does_not_overflow_the_stack() {
        const N: i64 = 100_000;
        let mut g = dag_with(&(1..=N).collect::<Vec<_>>());
        for id in 1..N {
            g.link(id, id + 1).unwrap();
        }
        assert_eq!(validate_structure(&g), Ok(()));
    }
}
