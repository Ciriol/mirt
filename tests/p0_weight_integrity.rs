//! P0 regression probes (plan note 106, MR 1 `agent/fix-p0-weight-integrity`).
//!
//! Each test reproduces a defect measured in the expert review (vault note
//! 105) and pins the fail-closed behaviour required by the P0 plan (note
//! 106). Written first against the unfixed code to record the failures
//! (phase 0 of the plan: 10 of 11 probes failed on `master` 47f55be), then
//! kept green by the MR 1 corrections, with exact error-variant assertions.
//!
//! Chantier A2 (note 126, arbitrage #5): probes needing an incoherent
//! fixture (weightless/dangling link) moved to `src/model.rs`
//! (`p0_weight_integrity_tests`, built through `adj_mut_raw`); the
//! pre-filled-adjacency payload probes are vacuous since payloads carry no
//! adjacency anymore (`UnexpectedAdjacency` is legacy). What remains here is
//! constructible through the public validated API only.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::{Dag, Graph, LinkError, Multitree, Node};
#[cfg(feature = "node-link-json")]
use mirt_core::{NodeLinkError, ValidationError};

/// Builds a `Multitree` graph with `i32` weights from (id, name) nodes and
/// (origin, dest, weight) links.
fn weighted_graph(nodes: &[(i64, &str)], links: &[(i64, i64, i32)]) -> Graph<Multitree, Node, i32> {
    let mut g: Graph<Multitree, Node, i32> = Graph::new();
    for &(id, name) in nodes {
        g.add_node(Node::new(id, name));
    }
    for &(o, d, w) in links {
        g.link_weighted(o, d, w).expect("valid weighted link");
    }
    g
}

#[test]
fn meld_preserves_edge_weights() {
    // Defect (note 105): meld re-applied links through tx.link, replacing
    // every weight with E::default() — a weight of 42 came out as 0.
    let mut a = weighted_graph(&[(1, "root")], &[]);
    let b = weighted_graph(&[(2, "x"), (3, "y")], &[(2, 3, 42)]);
    a.meld(&b).expect("meld ok");
    assert_eq!(
        a.edge_weight(2, 3),
        Some(&42),
        "meld must preserve the weights of the merged graph"
    );
}

#[test]
fn meld_preserves_weights_under_id_conflict() {
    // Same defect on the conflict path: conflicting nodes get fresh ids and
    // the remapped links must keep their original weights.
    let mut a = weighted_graph(&[(2, "taken"), (3, "taken-too")], &[(2, 3, 7)]);
    let b = weighted_graph(&[(2, "x"), (3, "y")], &[(2, 3, 42)]);
    a.meld(&b)
        .expect("meld ok: conflicting nodes get fresh ids");
    // The conflicting nodes of `b` were copied under fresh ids (> 3); the
    // assignment order of fresh ids is not part of the contract, so locate
    // the copied link between the two fresh nodes in either direction.
    let fresh: Vec<i64> = a.all_ids().into_iter().filter(|id| *id > 3).collect();
    assert_eq!(fresh.len(), 2);
    let (x, y) = (fresh[0], fresh[1]);
    let copied_weight = a.edge_weight(x, y).or_else(|| a.edge_weight(y, x)).copied();
    assert_eq!(
        copied_weight,
        Some(42),
        "meld must preserve weights after id remapping"
    );
    // Original link untouched.
    assert_eq!(a.edge_weight(2, 3), Some(&7));
}

#[test]
fn meld_preserves_non_copy_clone_weights() {
    // Weights only need Clone, not Copy: String weights must survive meld.
    let mut a: Graph<Multitree, Node, String> = Graph::new();
    a.add_node(Node::new(1, "root"));
    let mut b: Graph<Multitree, Node, String> = Graph::new();
    b.add_node(Node::new(2, "x"));
    b.add_node(Node::new(3, "y"));
    b.link_weighted(2, 3, "heavy".to_string()).expect("link ok");
    a.meld(&b).expect("meld ok");
    assert_eq!(a.edge_weight(2, 3).map(String::as_str), Some("heavy"));
}

#[test]
fn duplicate_subtree_preserves_internal_weights() {
    // Defect (note 105, read-confirmed): duplicate_subtree copied links
    // through tx.link, dropping the internal weights of the copied subtree.
    let mut g = weighted_graph(
        &[(1, "r"), (2, "a"), (3, "b"), (4, "c")],
        &[(1, 2, 10), (2, 3, 20), (2, 4, 30)],
    );
    let copy_root = g.duplicate_subtree(2, 1).expect("graft ok");
    assert!(copy_root > 4);
    // The copy of node 2 keeps its two outgoing weights.
    let copy_children: Vec<i64> = {
        let mut cs = g.children(copy_root).to_vec();
        cs.sort_unstable();
        cs
    };
    assert_eq!(copy_children.len(), 2);
    let weights: Vec<i32> = copy_children
        .iter()
        .map(|&c| *g.edge_weight(copy_root, c).expect("copied link weighted"))
        .collect();
    assert_eq!(
        weights,
        vec![20, 30],
        "duplicate_subtree must preserve the internal weights of the copy"
    );
    // The graft edge is new: it carries E::default() (documented contract).
    assert_eq!(g.edge_weight(1, copy_root), Some(&0));
}

#[test]
fn duplicate_subtree_unknown_source_is_an_error_not_a_panic() {
    // Latent panic fixed in passing: id_map[&src] indexed an empty map when
    // src was unknown.
    let mut g = weighted_graph(&[(1, "r")], &[]);
    let result =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| g.duplicate_subtree(99, 1)));
    match result {
        Ok(Err(LinkError::NodeNotFound(99))) => {}
        Ok(other) => panic!("expected NodeNotFound(99), got {other:?}"),
        Err(_) => panic!("duplicate_subtree panicked on an unknown source"),
    }
}

#[test]
fn unlink_reports_unknown_endpoints() {
    // Unknown origin/destination are reported as NodeNotFound, an absent
    // link as NotFound; the normal path still removes link and weight.
    let mut g: Graph<Multitree, Node, i32> = Graph::new();
    g.add_node(Node::new(1, "n1"));
    g.add_node(Node::new(2, "n2"));
    g.link_weighted(1, 2, 5).expect("valid link");
    assert_eq!(g.unlink(1, 99), Err(LinkError::NodeNotFound(99)));
    assert_eq!(g.unlink(99, 1), Err(LinkError::NodeNotFound(99)));
    assert_eq!(g.unlink(2, 1), Err(LinkError::NotFound));
    // Normal path still works and removes the weight.
    g.unlink(1, 2).expect("unlink ok");
    assert!(!g.has_child(1, 2));
    assert_eq!(g.edge_weight(1, 2), None);
}

#[cfg(feature = "node-link-json")]
#[test]
fn node_link_reader_refuses_a_payload_with_a_mismatched_id() {
    let json = r#"{"nodes":[{"id":1,"label":"n1"}],"links":[]}"#;
    let err = Graph::<Multitree, Node, i32>::from_node_link_json(json, |_id, label| {
        Node::new(42, label) // id different from the file id
    })
    .unwrap_err();
    assert!(matches!(
        err,
        NodeLinkError::InvalidPayload(ValidationError::NodeIdMismatch { key: 1, id: 42 })
    ));
}

#[test]
fn coherent_weighted_graphs_still_pass_through_the_swept_transformations() {
    // Preservation case: the fail-closed checks must not reject coherent
    // weighted inputs.
    let a = weighted_graph(&[(1, "a"), (2, "b")], &[(1, 2, 5)]);
    let b = weighted_graph(&[(3, "c"), (4, "d")], &[(3, 4, 6)]);
    let u = a.union(&b).expect("union ok");
    assert_eq!(u.edge_weight(1, 2), Some(&5));
    assert_eq!(u.edge_weight(3, 4), Some(&6));

    let i = a.intersection(&a).expect("intersection ok");
    assert_eq!(i.edge_weight(1, 2), Some(&5));

    let d = a.difference(&b).expect("difference ok");
    assert_eq!(d.edge_weight(1, 2), Some(&5));

    let mut c = weighted_graph(&[(1, "k"), (2, "m"), (3, "c")], &[(1, 2, 5), (2, 3, 7)]);
    c.contract_nodes(1, 2).expect("contract ok");
    assert_eq!(c.edge_weight(1, 3), Some(&7));
}

#[test]
fn dag_constraint_set_is_unaffected_by_the_weight_checks() {
    // Preservation case: plain unweighted (`E = ()`) construction through
    // the public API always inserts the weight entry.
    let mut g: Graph<Dag> = Graph::new();
    g.add_node(Node::new(1, "n1"));
    g.add_node(Node::new(2, "n2"));
    g.link(1, 2).unwrap();
    assert_eq!(g.validate_global(), Ok(()));
}
