//! P1 chantier A1 tests — MR `agent/refactor-p1a-node-hardening`
//! (plan note 116, arbitrages utilisateur 2026-12-28).
//!
//! Covers the new validated insertion `Graph::try_add_node` (duplicate id and
//! pre-filled adjacency refused, graph strictly unchanged on error) and the
//! chantier A1 API hardening: `Node` adjacency fields are private (read via
//! the `parents()` / `children()` getters), `get_mut` is doc-deprecated,
//! `add_node` remains the documented low-level path.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::ValidationError;
use mirt_core::constraints::Dag;
use mirt_core::model::{Graph, Node, NodeData};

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
fn try_add_node_refuses_prefilled_children() {
    let mut g: Graph<Dag> = Graph::new();
    g.try_add_node(node(1, "a")).unwrap();
    // payload with pre-filled adjacency, built through the public trait mutator
    let mut dirty = node(3, "c");
    dirty.add_child(1);
    let before = g.canonical_hash();
    match g.try_add_node(dirty) {
        Err(ValidationError::UnexpectedAdjacency { id }) => assert_eq!(id, 3),
        other => panic!("expected UnexpectedAdjacency {{ id: 3 }}, got {other:?}"),
    }
    assert_eq!(g.canonical_hash(), before);
    assert!(g.get(3).is_none());
}

#[test]
fn try_add_node_refuses_prefilled_parents() {
    let mut g: Graph<Dag> = Graph::new();
    let mut dirty = node(1, "a");
    dirty.add_parent(99);
    match g.try_add_node(dirty) {
        Err(ValidationError::UnexpectedAdjacency { id }) => assert_eq!(id, 1),
        other => panic!("expected UnexpectedAdjacency, got {other:?}"),
    }
    assert!(g.get(1).is_none());
}

#[test]
fn node_adjacency_fields_are_read_only_via_getters() {
    // P1 chantier A1: fields private, read via the inherent getters; the
    // trait mutators remain the (documented low-level) write path until
    // chantier A2 moves adjacency into `Graph`.
    let mut n = node(1, "a");
    assert!(n.parents().is_empty());
    assert!(n.children().is_empty());
    n.add_child(2);
    n.add_parent(0);
    assert_eq!(n.children(), &[2]);
    assert_eq!(n.parents(), &[0]);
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
