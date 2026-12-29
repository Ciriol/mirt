//! P1 fail-closed variant tests — MR P1-3 `agent/feat-p1-fallible-variants`
//! (plan note 111 item F, strategic cadrage note 113).
//!
//! `try_filter` / `try_transitive_reduction` are the fail-closed
//! counterparts of the infallible `filter` / `transitive_reduction`, whose
//! defaulting behaviour on incoherent input is documented debt from the
//! MR 1 bounded sweep (note 106). Ok-path tests characterize agreement with
//! the infallible versions on valid input; fail-closed probes build
//! incoherent input through the public `get_mut` bypass (a weightless
//! link) and assert the exact `LinkError::MissingWeight` witness.
//!
//! The MissingWeight probes are feature-independent: the weight lookup
//! lives in the try_ variants themselves, not behind a cfg gate. Deeper
//! propagation probes (Cycle / NodeNotFound on crate-internal fixtures)
//! live in `src/model.rs` unit tests (`p1_fallible_variant_tests`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::constraints::{Dag, Multitree};
use mirt_core::model::{Graph, LinkError, Node, NodeData};

fn node(id: i64, name: &str) -> Node {
    Node::new(id, name)
}

/// Valid weighted DAG: 1 -> 2 (w 42), 1 -> 3 (w 7), 2 -> 4 (w 5).
fn weighted_dag() -> Graph<Dag, Node, i32> {
    let mut g: Graph<Dag, Node, i32> = Graph::new();
    for id in 1..=4 {
        g.add_node(node(id, &format!("n{id}")));
    }
    g.link_weighted(1, 2, 42).unwrap();
    g.link_weighted(1, 3, 7).unwrap();
    g.link_weighted(2, 4, 5).unwrap();
    g
}

/// Incoherent graph: nodes 1..=3, valid link 1 -> 2 (w 42), plus a
/// weightless link 1 -> 3 created through the public `get_mut` bypass
/// (adjacency without weight entry and without backlink).
fn weightless_link_graph() -> Graph<Dag, Node, i32> {
    let mut g: Graph<Dag, Node, i32> = Graph::new();
    for id in 1..=3 {
        g.add_node(node(id, &format!("n{id}")));
    }
    g.link_weighted(1, 2, 42).unwrap();
    // weightless link via the public bypass: trait mutator (fields are
    // private since P1 chantier A1, note 116)
    g.get_mut(1).unwrap().add_child(3);
    g
}

#[test]
fn try_filter_agrees_with_filter_on_valid_input() {
    let g = weighted_dag();
    let keep = |n: &Node| n.id != 3;
    let infallible = g.filter(keep);
    let fallible = g.try_filter(keep).expect("valid input");
    assert_eq!(infallible.canonical_hash(), fallible.canonical_hash());
    // weights preserved on kept links, links to removed nodes dropped
    assert_eq!(fallible.edge_weight(1, 2), Some(&42));
    assert_eq!(fallible.edge_weight(2, 4), Some(&5));
    assert!(!fallible.has_child(1, 3));
}

#[test]
fn try_filter_keep_all_is_identity_on_valid_input() {
    let g = weighted_dag();
    let out = g.try_filter(|_| true).expect("valid input");
    assert_eq!(out.canonical_hash(), g.canonical_hash());
    assert_eq!(out.edge_weight(1, 2), Some(&42));
    assert_eq!(out.edge_weight(1, 3), Some(&7));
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
        other => panic!("expected MissingWeight {{ origin: 1, destination: 3 }}, got {other:?}"),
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
fn try_transitive_reduction_identity_on_valid_multitree() {
    // on a valid multitree every edge is essential → identity
    let mut g: Graph<Multitree, Node, i32> = Graph::new();
    for id in 1..=4 {
        g.add_node(node(id, &format!("n{id}")));
    }
    g.link_weighted(1, 2, 42).unwrap();
    g.link_weighted(2, 3, 7).unwrap();
    g.link_weighted(1, 4, 5).unwrap();
    let out = g.try_transitive_reduction().expect("valid multitree");
    assert_eq!(out.canonical_hash(), g.canonical_hash());
}

#[test]
fn try_transitive_reduction_removes_redundant_edge_on_dag() {
    // DAG with a redundant edge: 1 -> 2, 2 -> 3, 1 -> 3 (1 -> 3 via 2)
    let mut g: Graph<Dag, Node, i32> = Graph::new();
    for id in 1..=3 {
        g.add_node(node(id, &format!("n{id}")));
    }
    g.link_weighted(1, 2, 1).unwrap();
    g.link_weighted(2, 3, 2).unwrap();
    g.link_weighted(1, 3, 3).unwrap();
    let out = g.try_transitive_reduction().expect("valid dag");
    assert!(out.has_child(1, 2));
    assert!(out.has_child(2, 3));
    assert!(!out.has_child(1, 3), "1 -> 3 is redundant via 2");
    assert_eq!(out.edge_weight(1, 2), Some(&1));
    // agrees with the infallible version on valid input
    assert_eq!(
        out.canonical_hash(),
        g.transitive_reduction().canonical_hash()
    );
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
        other => panic!("expected MissingWeight {{ origin: 1, destination: 3 }}, got {other:?}"),
    }
}

// Axe 1 anti-dérive (note vault 124) : côté infaillible des paires filter/TR
//
// The tests below pin the INFALLIBLE side of the deliberately distinct
// contracts (P1 debt, note 106): on the same incoherent input (a kept
// weightless link), `filter` / `transitive_reduction` default the missing
// weight to `E::default()` while `try_filter` /
// `try_transitive_reduction` fail closed with `MissingWeight`. These tests
// fail if a future refactor unifies the two behaviours.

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
        other => panic!("expected MissingWeight {{ origin: 1, destination: 3 }}, got {other:?}"),
    }
}

// Axe 2 anti-dérive (note vault 124) : sondes mineures — déterminisme du
// premier témoin MissingWeight de try_transitive_reduction avec plusieurs
// liens weightless, et normalisation clé/id de la boucle inline d'union
// (ce dernier dans src/model.rs, module lot_b_regression_tests).

/// Mirror of `try_filter_error_witness_is_deterministic` (src/model.rs,
/// `p1_fallible_variant_tests`) for `try_transitive_reduction`: two
/// weightless links 1 -> 4 and 1 -> 3 created through the public bypass in
/// REVERSE sorted order (children unsorted: [2, 4, 3]). On this fixture
/// both weightless edges are non-redundant (no other child of 1 reaches 3
/// nor 4), so they are kept, and the weight check fires on the first one
/// in the internally sorted id/children order — the witness must be
/// (1, 3) on every repetition, regardless of insertion order.
#[test]
fn try_transitive_reduction_first_witness_deterministic() {
    let mut g: Graph<Dag, Node, i32> = Graph::new();
    for id in 1..=4 {
        g.add_node(node(id, &format!("n{id}")));
    }
    g.link_weighted(1, 2, 42).unwrap(); // valid weighted link
    // two weightless links via the public bypass, in reverse sorted order
    g.get_mut(1).unwrap().add_child(4);
    g.get_mut(1).unwrap().add_child(3); // children unsorted: [2, 4, 3]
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
