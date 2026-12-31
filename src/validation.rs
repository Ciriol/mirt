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
//! 3. **Weights, both directions**: every weight entry matches an existing
//!    link (no orphan weight), and every link has its weight entry (no
//!    weightless link);
//! 4. **Acyclicity**: iterative DFS over all components (including rootless
//!    ones), with a witness node on the cycle.
//!
//! The checks never panic on incoherent input (e.g. deserialized without
//! validation) and do **not** touch the incremental closure (phase-0
//! decision: dormant by default, explicit `try_rebuild_closure()` opt-in); the
//! future `GraphBuilder` will apply the closure policy at `build()` time.

use std::collections::HashSet;

use crate::constraints::Constraints;
use crate::index::IndexType;
use crate::model::{Graph, NodeData};

/// Structured error returned by
/// [`Graph::validate_global`](crate::model::Graph::validate_global): the
/// **first** violation found, with a witness when possible. `from`/`to`
/// witnesses are always in **link direction** (`from -> to`). See the
/// [module](self) docs for the check order.
///
/// `#[non_exhaustive]`: new variants may be added in any release — match with
/// a wildcard arm.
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
    /// A node id already present in the graph — refused by
    /// [`Graph::try_add_node`](crate::model::Graph::try_add_node)
    /// (P1 chantier A1, note 116) instead of silently replacing the node.
    #[error("duplicate node id {0}")]
    DuplicateId(Ix),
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
    /// exist. `from -> to` is the dangling reference **in link direction**
    /// (for a dangling parent `p` of node `id`: `from = p`, `to = id`).
    #[error("reference {from} -> {to} mentions an unknown node")]
    DanglingLink {
        /// Link origin (the referencing endpoint when it is a parent).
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
    /// A link present in the adjacency lists has no entry in the weight
    /// table. Construction paths that create links (`link`, `link_weighted`,
    /// the builder, the readers) always insert the weight entry; this error
    /// catches incoherent inputs (hand edits through `get_mut`,
    /// unvalidated deserialization).
    #[error("missing weight for link {from} -> {to}")]
    MissingWeight {
        /// Link origin.
        from: Ix,
        /// Link destination.
        to: Ix,
    },
    /// A payload presented for insertion already carries adjacency
    /// (`parents`/`children` non-empty). Adjacency must be built through the
    /// validated link operations, never smuggled inside a node payload.
    /// **Legacy since chantier A2** (note 126): payloads no longer carry
    /// adjacency, so no current code path returns this variant; kept for
    /// backward compatibility of the `#[non_exhaustive]` enum.
    #[error("payload for node {id} carries pre-filled adjacency")]
    UnexpectedAdjacency {
        /// Id of the node whose payload carries adjacency.
        id: Ix,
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
/// documented at module level): node storage, adjacency and weights checked
/// in **both** directions (no orphan weight, no weightless link).
/// Acyclicity and constraint-specific rules are deliberately left to
/// [`validate_structure`] and [`crate::constraints::GlobalConstraints`].
/// Expected O(V log V + E log E), with sorted ids/keys keeping the reported
/// witness deterministic. Returns the first violation found.
pub(crate) fn validate_coherence<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
    g: &Graph<C, N, E, Ix>,
) -> Result<(), ValidationError<Ix>> {
    let ids = g.all_ids(); // sorted: deterministic witnesses
    // Chantier A3 (lot A3-1, arbitrage 2026-12-30 « cache local des slices ») :
    // bind de la map d'adjacence une fois — les boucles ci-dessous font un
    // seul get par nœud (entrée réutilisée pour children ET parents) au lieu
    // de 3 (get payload + children + parents). L'itération reste sur `ids`
    // triés : l'ordre des témoins d'erreur est contractuel (déterministe).
    let adj = g.adj_entries();

    // Step 1 — node storage: key == payload id, adjacency references
    // existing nodes. Chantier A2 (note 126): the adjacency lists live in
    // `Graph::adj`, read through `Graph::children`/`Graph::parents`.
    for &id in &ids {
        let Some(n) = g.get(id) else { continue };
        if n.id() != id {
            return Err(ValidationError::NodeIdMismatch {
                key: id,
                id: n.id(),
            });
        }
        // Invariant dense (A2) : clés adj == nœuds ; `else { continue }`
        // garde le contrat never-panic sur graphe incohérent.
        let Some(a) = adj.get(&id) else { continue };
        for &c in &a.children {
            if !g.nodes().contains_key(&c) {
                return Err(ValidationError::DanglingLink { from: id, to: c });
            }
        }
        for &p in &a.parents {
            if !g.nodes().contains_key(&p) {
                // Witness in link direction (p -> id), consistent with
                // DuplicateLink / AsymmetricLink — not { from: id, to: p }.
                return Err(ValidationError::DanglingLink { from: p, to: id });
            }
        }
    }

    // Step 2 — adjacency: no self-loop, no duplicate, reciprocal backlinks.
    // Edge sets are built once from both sides, then cross-checked in
    // expected O(V + E).
    let mut child_edges: HashSet<(Ix, Ix)> = HashSet::new();
    let mut parent_edges: HashSet<(Ix, Ix)> = HashSet::new();
    for &id in &ids {
        // A3-1 : l'entrée adj subsume le check défensif `g.get(id).is_none()`
        // (clés adj == nœuds ; `ids` vient de all_ids()).
        let Some(a) = adj.get(&id) else { continue };
        let mut seen: HashSet<Ix> = HashSet::new();
        for &c in &a.children {
            if c == id {
                return Err(ValidationError::SelfLoop(id));
            }
            if !seen.insert(c) {
                return Err(ValidationError::DuplicateLink { from: id, to: c });
            }
            child_edges.insert((id, c));
        }
        let mut seen_p: HashSet<Ix> = HashSet::new();
        for &p in &a.parents {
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
        let Some(a) = adj.get(&id) else { continue };
        for &c in &a.children {
            if !parent_edges.contains(&(id, c)) {
                return Err(ValidationError::AsymmetricLink { from: id, to: c });
            }
        }
        for &p in &a.parents {
            if !child_edges.contains(&(p, id)) {
                return Err(ValidationError::AsymmetricLink { from: p, to: id });
            }
        }
    }

    // Step 3 — weights, both directions. Keys are sorted so the reported
    // witness is deterministic. First weight -> link (orphan entries),
    // then link -> weight (a link with no weight entry).
    let mut weight_keys: Vec<(Ix, Ix)> = g.weights().keys().copied().collect();
    weight_keys.sort_unstable();
    for (o, d) in weight_keys {
        if !child_edges.contains(&(o, d)) {
            return Err(ValidationError::OrphanWeight { from: o, to: d });
        }
    }
    let mut edge_list: Vec<(Ix, Ix)> = child_edges.iter().copied().collect();
    edge_list.sort_unstable();
    for (o, d) in edge_list {
        if !g.weights().contains_key(&(o, d)) {
            return Err(ValidationError::MissingWeight { from: o, to: d });
        }
    }

    Ok(())
}

/// Insertion-time payload contract shared by the builder, the transaction
/// and the readers: a payload presented for a node id must report that same
/// id. Since chantier A2 (note 126) payloads carry no adjacency at all, so
/// the historical `UnexpectedAdjacency` check is vacuous: adjacency is built
/// exclusively through the validated link operations, in `Graph::adj`.
///
/// `Graph::add_node` itself stays a documented low-level path (P1 debt): the
/// check lives at the validated insertion points, not in the raw primitive.
pub(crate) fn check_fresh_payload<N: NodeData<Ix>, Ix: IndexType>(
    expected_id: Ix,
    payload: &N,
) -> Result<(), ValidationError<Ix>> {
    if payload.id() != expected_id {
        return Err(ValidationError::NodeIdMismatch {
            key: expected_id,
            id: payload.id(),
        });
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
        if g.get(id).is_none() {
            continue;
        }
        for &c in g.children(id) {
            if !g.nodes().contains_key(&c) {
                return Some(ValidationError::DanglingLink { from: id, to: c });
            }
        }
        for &p in g.parents(id) {
            if !g.nodes().contains_key(&p) {
                // Witness in link direction (p -> id), as above.
                return Some(ValidationError::DanglingLink { from: p, to: id });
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
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    //! Unit tests for the structural checks, built through the public API
    //! plus the documented `get_mut` bypass and the crate-private
    //! `apply_link_raw` (the same way incoherent graphs arise in practice:
    //! hand edits, unvalidated imports). Tests that need a *weighted*
    //! incoherent graph (cycle, diamond, domain rule) live here because the
    //! public API cannot build one: `link_weighted` validates, the `get_mut`
    //! bypass creates weightless links, and JSON fixtures cannot carry
    //! weights (tuple-keyed maps are not JSON-deserializable).
    use super::*;
    use crate::constraints::{Dag, DateRooted, Multitree};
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
    #[allow(deprecated)] // intentional low-level fixture, not a valid update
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
        g.adj_mut_raw(1).unwrap().children.push(1);
        assert_eq!(validate_structure(&g), Err(ValidationError::SelfLoop(1)));
    }

    #[test]
    fn duplicate_link_is_detected() {
        let mut g = dag_with(&[1, 2]);
        g.link(1, 2).unwrap();
        g.adj_mut_raw(1).unwrap().children.push(2);
        assert_eq!(
            validate_structure(&g),
            Err(ValidationError::DuplicateLink { from: 1, to: 2 })
        );
    }

    #[test]
    fn dangling_reference_is_detected() {
        let mut g = dag_with(&[1]);
        g.adj_mut_raw(1).unwrap().children.push(99);
        assert_eq!(
            validate_structure(&g),
            Err(ValidationError::DanglingLink { from: 1, to: 99 })
        );
    }

    #[test]
    fn dangling_parent_witness_is_in_link_direction() {
        // Pin (lot 20 MINEUR): a dangling *parent* p of id is reported as
        // from = p, to = id (link direction p -> id), like DuplicateLink /
        // AsymmetricLink — not from = id, to = p.
        let mut g = dag_with(&[1]);
        // Fixture incohérente via le bypass crate-interne `adj_mut_raw`
        // (chantier A2 : les mutators structurels publics ont disparu).
        g.adj_mut_raw(1).unwrap().parents.push(99);
        assert_eq!(
            validate_structure(&g),
            Err(ValidationError::DanglingLink { from: 99, to: 1 })
        );
        assert_eq!(
            first_dropped_by_compact_ids(&g),
            Some(ValidationError::DanglingLink { from: 99, to: 1 })
        );
    }

    #[test]
    fn asymmetric_link_is_detected_in_both_directions() {
        // Child side without the parent backlink.
        let mut g = dag_with(&[1, 2]);
        g.adj_mut_raw(1).unwrap().children.push(2);
        assert_eq!(
            validate_structure(&g),
            Err(ValidationError::AsymmetricLink { from: 1, to: 2 })
        );
        // Parent side without the child backlink.
        let mut g = dag_with(&[1, 2]);
        g.adj_mut_raw(2).unwrap().parents.push(1);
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
        // Remove the link from both adjacency sides (documented raw
        // adjacency bypass, chantier A2): the weight entry is left orphaned.
        g.adj_mut_raw(1).unwrap().children.retain(|&c| c != 2);
        g.adj_mut_raw(2).unwrap().parents.retain(|&p| p != 1);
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
        // Close the cycle 1 -> 2 -> 3 -> 1 through the crate-private raw
        // helper (weighted, so the weight checks stay satisfied and the
        // acyclicity step is what gets exercised).
        g.apply_link_raw(3, 1, ());
        match g.validate_global() {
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
        g.apply_link_raw(2, 3, ());
        g.apply_link_raw(3, 2, ());
        match g.validate_global() {
            Err(ValidationError::Cycle { witness }) => {
                assert!([2, 3].contains(&witness), "witness {witness}")
            }
            other => panic!("expected Cycle, got {other:?}"),
        }
    }

    #[test]
    fn diamond_is_reported_with_witness_under_multitree_only() {
        // Moved from tests/validation.rs: the weighted bypass requires the
        // crate-private apply_link_raw (see module comment).
        let mut g: Graph<Multitree> = Graph::new();
        for id in 1..=4 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.apply_link_raw(1, 2, ());
        g.apply_link_raw(1, 3, ());
        g.apply_link_raw(2, 4, ());
        g.apply_link_raw(3, 4, ());
        assert_eq!(
            g.validate_global(),
            Err(ValidationError::Diamond { from: 1, to: 4 })
        );
    }

    #[test]
    fn date_rooted_domain_rule_is_checked() {
        // Moved from tests/validation.rs (weighted bypass, see module
        // comment). Violation: the date node receives a parent.
        let mut g: Graph<DateRooted<Multitree>> = Graph::new();
        g.add_node(Node::new(1, "2026-01-15"));
        g.add_node(Node::new(2, "task"));
        g.apply_link_raw(2, 1, ());
        assert!(matches!(
            g.validate_global(),
            Err(ValidationError::DomainRule { node: 1, .. })
        ));

        // Delegation: a diamond under DateRooted<Multitree> is still
        // reported (the wrapped constraint set is consulted first).
        let mut g: Graph<DateRooted<Multitree>> = Graph::new();
        for id in 1..=4 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.apply_link_raw(1, 2, ());
        g.apply_link_raw(1, 3, ());
        g.apply_link_raw(2, 4, ());
        g.apply_link_raw(3, 4, ());
        assert!(matches!(
            g.validate_global(),
            Err(ValidationError::Diamond { .. })
        ));
    }

    #[test]
    fn missing_weight_is_detected() {
        // Symmetric adjacency with no weight entry (the raw adjacency
        // bypass, chantier A2): the link -> weight direction must be refused.
        let mut g: Graph<Dag, Node, i32> = Graph::new();
        g.add_node(Node::new(1, "n1"));
        g.add_node(Node::new(2, "n2"));
        g.adj_mut_raw(1).unwrap().children.push(2);
        g.adj_mut_raw(2).unwrap().parents.push(1);
        assert_eq!(
            validate_structure(&g),
            Err(ValidationError::MissingWeight { from: 1, to: 2 })
        );
    }

    #[test]
    fn orphan_weight_is_reported_before_missing_weight() {
        // Documented error order: the weight -> link check runs first.
        let mut g: Graph<Dag, Node, i32> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link_weighted(1, 2, 7).unwrap();
        // Orphan the weight (1, 2) by removing the link on both sides...
        g.adj_mut_raw(1).unwrap().children.retain(|&c| c != 2);
        g.adj_mut_raw(2).unwrap().parents.retain(|&p| p != 1);
        // ...and create a different, weightless link 1 -> 3.
        g.adj_mut_raw(1).unwrap().children.push(3);
        g.adj_mut_raw(3).unwrap().parents.push(1);
        assert_eq!(
            validate_structure(&g),
            Err(ValidationError::OrphanWeight { from: 1, to: 2 })
        );
    }

    #[test]
    fn fresh_payload_contract_is_enforced() {
        let ok = Node::new(1, "n1");
        assert_eq!(check_fresh_payload(1, &ok), Ok(()));

        let wrong_id = Node::new(2, "n2");
        assert_eq!(
            check_fresh_payload(1, &wrong_id),
            Err(ValidationError::NodeIdMismatch { key: 1, id: 2 })
        );

        // Chantier A2 (note 126): payloads no longer carry adjacency, so the
        // historical `UnexpectedAdjacency` refusal is vacuous (the variant
        // stays in the `#[non_exhaustive]` enum for compatibility; no code
        // path returns it). The contract is now id-consistency only — any
        // payload with the right id passes, whatever its domain hooks:
        assert_eq!(check_fresh_payload(7, &Node::new(7, "2026-12-29")), Ok(()));
        assert_eq!(
            check_fresh_payload(3, &crate::model::PayloadNode::new(3, "p")),
            Ok(())
        );
    }

    /// Moved from tests/validation.rs (chantier A2, arbitrage #5): the
    /// dangling-reference fixture needs the crate-internal raw adjacency
    /// bypass. Both audits must reject the corrupted graph.
    #[cfg(not(feature = "unchecked"))]
    #[test]
    fn corrupted_graphs_are_rejected_by_both_audits() {
        let mut g: Graph<Multitree> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();
        // Dangling reference through the raw adjacency bypass: both audits
        // must reject.
        g.adj_mut_raw(3).unwrap().children.push(99);
        assert!(!g.check_invariants().is_empty());
        assert!(g.validate_global().is_err());
    }

    #[test]
    fn deep_chain_does_not_overflow_the_stack() {
        // Built through the crate-private raw helper (weighted,
        // unvalidated): validate_global then exercises the iterative cycle
        // AND diamond DFS at depth N. Moved from tests/validation.rs, whose
        // JSON fixture cannot carry weights (tuple-keyed maps are not
        // JSON-deserializable) and is now refused fail-closed.
        const N: i64 = 100_000;
        let mut g: Graph<Multitree> = Graph::new();
        for id in 1..=N {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        for id in 1..N {
            g.apply_link_raw(id, id + 1, ());
        }
        assert_eq!(g.validate_global(), Ok(()));
    }

    /// Chantier A2 (note 126): serde v2 equivalent of the historical
    /// `deep_json_import_without_weights_is_refused_without_stack_overflow`
    /// (ex-tests/validation.rs, old wire format — removed with the format
    /// change). A v2 document with N = 100_000 nodes and N links whose FIRST
    /// link targets an unknown id: parsing walks the whole depth and the
    /// fail-closed rebuild refuses immediately — no stack overflow.
    ///
    /// Coverage split (the v2 rebuild validates each link, so a full-depth
    /// walk is quadratic and infeasible at N = 100_000): the deep REBUILD and
    /// validation paths are pinned by `deep_chain_does_not_overflow_the_stack`
    /// above (N = 100_000 through `apply_link_raw`); this test pins the deep
    /// PARSE + refusal path of the v2 import.
    #[test]
    fn deep_json_v2_import_refused_at_depth_without_stack_overflow() {
        const N: i64 = 100_000;
        let mut json = String::from("{\"nodes\":{");
        for id in 1..=N {
            if id > 1 {
                json.push(',');
            }
            json.push_str(&format!(
                "\"{id}\":{{\"id\":{id},\"name\":\"n{id}\",\"alias\":null,\"created\":0,\"completed\":null}}"
            ));
        }
        json.push_str("},\"links\":[");
        // First link targets an unknown id -> refused immediately.
        json.push_str(&format!(
            "{{\"origin\":1,\"dest\":{},\"weight\":null}}",
            N + 1
        ));
        for id in 1..N {
            json.push_str(&format!(
                ",{{\"origin\":{id},\"dest\":{},\"weight\":null}}",
                id + 1
            ));
        }
        json.push_str("]}");
        // Refused fail-closed (link to an unknown id) after parsing the whole
        // depth — no stack overflow. Same assertion form as the other import
        // refusal tests (serde errors are not structurally matchable).
        assert!(serde_json::from_str::<Graph<Multitree, Node>>(&json).is_err());
    }
}
