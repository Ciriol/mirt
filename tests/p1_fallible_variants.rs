//! P1 fail-closed variant tests — MR P1-3 `agent/feat-p1-fallible-variants`
//! (plan note 111 item F, strategic cadrage note 113).
//!
//! `try_filter` / `try_transitive_reduction` are the fail-closed
//! counterparts of the infallible `filter` / `transitive_reduction`, whose
//! defaulting behaviour on incoherent input is documented debt from the
//! MR 1 bounded sweep (note 106). Ok-path tests characterize agreement with
//! the infallible versions on valid input. Since chantier A2 (note 126) the
//! incoherent fixtures (a weightless link) cannot be built from `tests/` —
//! those probes live in `src/model.rs` unit tests
//! (`p1_fallible_variant_tests`), built through `adj_mut_raw`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::constraints::{Dag, Multitree};
use mirt_core::model::{Graph, Node};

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

// Axe 2 anti-dérive (note vault 124) : sondes mineures — déterminisme du
// premier témoin MissingWeight de try_transitive_reduction avec plusieurs
// liens weightless, et normalisation clé/id de la boucle inline d'union
// (ce dernier dans src/model.rs, module lot_b_regression_tests).
