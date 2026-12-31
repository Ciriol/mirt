//! Crate-internal probes for the P1 MR 3 fail-closed variants
//! (`try_filter` / `try_transitive_reduction`): fixtures that the public
//! API cannot build (weighted incoherent graphs via `apply_link_raw`,
//! private weight table) — the integration probes in
//! `tests/p1_fallible_variants.rs` cover the public-bypass cases.
use super::super::*;
use crate::constraints::Dag;
#[cfg(not(feature = "unchecked"))]
use crate::constraints::Multitree;

/// Weighted cycle 1 -> 2 -> 1 built crate-internally: the fail-closed
/// re-application must propagate `Cycle` (deterministic witness: ids
/// sorted, 1 re-applied before 2) where the infallible `filter`
/// silently ignores the rejected re-application.
#[cfg(not(feature = "unchecked"))]
#[test]
fn try_filter_propagates_cycle_on_incoherent_source() {
    let mut g: Graph<Multitree, Node, i32> = Graph::new();
    for id in 1..=2 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.apply_link_raw(1, 2, 42);
    g.apply_link_raw(2, 1, 7); // weighted backlink: closes the cycle
    match g.try_filter(|_| true) {
        Err(LinkError::Cycle) => {}
        other => panic!("expected Cycle, got {other:?}"),
    }
    // the infallible version does not panic but drops the refused link
    // (which one survives depends on HashMap iteration order)
    let out = g.filter(|_| true);
    assert_ne!(
        out.has_child(1, 2),
        out.has_child(2, 1),
        "exactly one of the two cycle links survives the infallible filter"
    );
}

/// Dangling child 1 -> 99 with a weight entry (crate-internal fixture):
/// `try_transitive_reduction` propagates `NodeNotFound(99)` where the
/// infallible version ignores the rejected re-application.
#[test]
fn try_transitive_reduction_propagates_node_not_found_on_dangling_child() {
    let mut g: Graph<Dag, Node, i32> = Graph::new();
    for id in 1..=2 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.apply_link_raw(1, 2, 42);
    // dangling adjacency 1 -> 99 with a weight entry (99 does not exist)
    if let Some(o) = g.adj_mut_raw(1) {
        o.children.push(99);
    }
    g.weights.insert((1, 99), 5);
    match g.try_transitive_reduction() {
        Err(LinkError::NodeNotFound(99)) => {}
        other => panic!("expected NodeNotFound(99), got {other:?}"),
    }
}

/// Determinism of the error witness: the same incoherent input yields
/// the same first error across repeated runs (sorted re-application).
#[test]
fn try_filter_error_witness_is_deterministic() {
    let mut g: Graph<Dag, Node, i32> = Graph::new();
    for id in 1..=4 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.apply_link_raw(1, 2, 42);
    // two weightless links: 1 -> 3 and 1 -> 4 (children sorted: 3 < 4)
    if let Some(o) = g.adj_mut_raw(1) {
        o.children.push(4);
        o.children.push(3);
    }
    for _ in 0..8 {
        match g.try_filter(|_| true) {
            Err(LinkError::MissingWeight {
                origin,
                destination,
            }) => assert_eq!((origin, destination), (1, 3)),
            other => {
                panic!("expected MissingWeight {{ origin: 1, destination: 3 }}, got {other:?}")
            }
        }
    }
}

// ── Moved from tests/p1_fallible_variants.rs (chantier A2, arbitrage #5):
// incoherent fixtures (weightless link) need the crate-internal raw
// adjacency bypass `adj_mut_raw`. The MissingWeight probes are
// feature-independent: the weight lookup lives in the try_ variants
// themselves, not behind a cfg gate.

/// Incoherent graph: nodes 1..=3, valid link 1 -> 2 (w 42), plus a
/// weightless link 1 -> 3 (adjacency without weight entry and without
/// backlink).
fn weightless_link_graph() -> Graph<Dag, Node, i32> {
    let mut g: Graph<Dag, Node, i32> = Graph::new();
    for id in 1..=3 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link_weighted(1, 2, 42).unwrap();
    g.adj_mut_raw(1).unwrap().children.push(3);
    g
}

#[test]
fn try_filter_refuses_weightless_link_with_exact_witness() {
    let g = weightless_link_graph();
    match g.try_filter(|_| true) {
        Err(LinkError::MissingWeight {
            origin,
            destination,
        }) => {
            assert_eq!((origin, destination), (1, 3));
        }
        other => {
            panic!("expected MissingWeight {{ origin: 1, destination: 3 }}, got {other:?}")
        }
    }
}

#[test]
fn try_filter_predicate_can_exclude_the_incoherent_link() {
    // keeping only nodes 1 and 2 drops the weightless 1 -> 3 link: Ok
    let g = weightless_link_graph();
    let out = g
        .try_filter(|n| n.id <= 2)
        .expect("incoherent link excluded by the predicate");
    assert!(out.has_child(1, 2));
    assert!(!out.has_child(1, 3));
    assert_eq!(out.edge_weight(1, 2), Some(&42));
}

#[test]
fn try_transitive_reduction_refuses_weightless_link() {
    let g = weightless_link_graph();
    // 1 -> 3 is not redundant (no other child of 1 reaches 3), so the
    // weight check fires with a deterministic witness
    match g.try_transitive_reduction() {
        Err(LinkError::MissingWeight {
            origin,
            destination,
        }) => {
            assert_eq!((origin, destination), (1, 3));
        }
        other => {
            panic!("expected MissingWeight {{ origin: 1, destination: 3 }}, got {other:?}")
        }
    }
}

// Axe 1 anti-dérive (note vault 124) : côté infaillible des paires
// filter/TR — the same incoherent input, two deliberately distinct
// contracts.

#[test]
fn filter_defaults_weight_on_weightless_kept_link() {
    // Pins the infallible side of the deliberately distinct contract
    // (P1 debt, note 106): the infallible variant defaults, the
    // fail-closed variant refuses.
    let g = weightless_link_graph();
    let out = g.filter(|_| true);
    assert!(
        out.has_child(1, 3),
        "weightless link is KEPT infallible-side"
    );
    assert_eq!(
        out.edge_weight(1, 3),
        Some(&0),
        "weight defaulted to i32::default()"
    );
    assert_eq!(
        out.edge_weight(1, 2),
        Some(&42),
        "valid link keeps its weight"
    );
}

#[test]
fn transitive_reduction_defaults_weight_on_weightless_kept_edge() {
    // 1 -> 3 is not redundant on this fixture: no other child of 1
    // reaches 3, so the edge is kept with the defaulted weight 0.
    let g = weightless_link_graph();
    let out = g.transitive_reduction();
    assert!(out.has_child(1, 3), "non-redundant weightless edge is KEPT");
    assert_eq!(
        out.edge_weight(1, 3),
        Some(&0),
        "weight defaulted to i32::default()"
    );
    assert_eq!(
        out.edge_weight(1, 2),
        Some(&42),
        "valid edge keeps its weight"
    );
}

#[test]
fn infallible_defaults_vs_fallible_refuses_same_input() {
    // Same incoherent input, two deliberately different contracts: this
    // test fails if a future refactor unifies the behaviours.
    let g = weightless_link_graph();
    let infallible = g.filter(|_| true);
    assert_eq!(infallible.edge_weight(1, 3), Some(&0));
    match g.try_filter(|_| true) {
        Err(LinkError::MissingWeight {
            origin,
            destination,
        }) => {
            assert_eq!((origin, destination), (1, 3));
        }
        other => {
            panic!("expected MissingWeight {{ origin: 1, destination: 3 }}, got {other:?}")
        }
    }
}

/// Mirror of `try_filter_error_witness_is_deterministic` for
/// `try_transitive_reduction`: two weightless links 1 -> 4 and 1 -> 3
/// injected through the raw adjacency bypass in REVERSE sorted order
/// (children unsorted: [2, 4, 3]). On this fixture both weightless edges
/// are non-redundant (no other child of 1 reaches 3 nor 4), so they are
/// kept, and the weight check fires on the first one in the internally
/// sorted id/children order — the witness must be (1, 3) on every
/// repetition, regardless of insertion order.
#[test]
fn try_transitive_reduction_first_witness_deterministic() {
    let mut g: Graph<Dag, Node, i32> = Graph::new();
    for id in 1..=4 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link_weighted(1, 2, 42).unwrap(); // valid weighted link
    // two weightless links via the raw adjacency bypass, in reverse
    // sorted order
    g.adj_mut_raw(1).unwrap().children.push(4);
    g.adj_mut_raw(1).unwrap().children.push(3); // children unsorted: [2, 4, 3]
    for _ in 0..8 {
        match g.try_transitive_reduction() {
            Err(LinkError::MissingWeight {
                origin,
                destination,
            }) => assert_eq!((origin, destination), (1, 3)),
            other => {
                panic!("expected MissingWeight {{ origin: 1, destination: 3 }}, got {other:?}")
            }
        }
    }
}
