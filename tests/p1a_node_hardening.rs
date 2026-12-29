//! P1 chantier A1 tests — MR `agent/refactor-p1a-node-hardening`
//! (plan note 116, arbitrages utilisateur 2026-12-28).
//!
//! Covers the validated insertion `Graph::try_add_node` (duplicate id
//! refused, graph strictly unchanged on error), `get_mut` doc-deprecated,
//! and `add_node` remaining the documented low-level path. Since chantier
//! A2 (note 126) payloads carry no adjacency at all: the historical
//! `UnexpectedAdjacency` refusal is vacuous (kept in the
//! `#[non_exhaustive]` enum for compatibility) and the `Node` adjacency
//! getters/mutators are gone — adjacency is read with `Graph::parents` /
//! `Graph::children` and built through the validated link operations.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::ValidationError;
use mirt_core::constraints::Dag;
use mirt_core::model::{Graph, Node};

fn node(id: i64, name: &str) -> Node {
    Node::new(id, name)
}

#[test]
fn try_add_node_inserts_a_fresh_node() {
    let mut g: Graph<Dag> = Graph::new();
    g.try_add_node(node(1, "a")).expect("fresh node");
    assert!(g.get(1).is_some());
    assert_eq!(g.get(1).unwrap().name, "a");
}

#[test]
fn try_add_node_refuses_a_duplicate_id_with_exact_witness() {
    let mut g: Graph<Dag> = Graph::new();
    g.try_add_node(node(1, "a")).unwrap();
    let before = g.canonical_hash();
    match g.try_add_node(node(1, "b")) {
        Err(ValidationError::DuplicateId(id)) => assert_eq!(id, 1),
        other => panic!("expected DuplicateId(1), got {other:?}"),
    }
    // atomicity: graph strictly unchanged, original payload preserved
    assert_eq!(g.canonical_hash(), before);
    assert_eq!(g.get(1).unwrap().name, "a");
}

#[test]
fn add_node_low_level_path_still_works() {
    // add_node remains the documented low-level path (arbitrage A1):
    // silent replacement of an existing id, as documented.
    let mut g: Graph<Dag> = Graph::new();
    g.add_node(node(1, "a"));
    g.add_node(node(1, "b"));
    assert_eq!(g.get(1).unwrap().name, "b");
}
