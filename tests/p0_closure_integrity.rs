//! P0 regression probes — MR 2 `agent/fix-p0-closure-integrity` (plan note
//! 106, defect reproduced in the expert review note 105).
//!
//! Phase 0 record: written against the UNFIXED code (old `rebuild_closure`
//! API), **3/3 probes failed** — the cycle was ACCEPTED (`Ok(())`) and a
//! valid link was wrongly REFUSED (`Err(Cycle)`) because stale closure maps
//! stayed authoritative after `get_mut` / `add_node` bypasses. This file is
//! now migrated to the fail-closed `try_rebuild_closure` API with exact
//! error-variant assertions.
//!
//! Link-behavior probes are gated on `not(feature = "unchecked")`: under
//! `unchecked`, `link()` skips constraint validation (cycle/diamond checks)
//! BY DESIGN, so cycle-refusal assertions cannot hold there — same pattern
//! as tests/validation.rs. The fail-closed rebuild probe is
//! feature-independent (validate_global is not gated).

#![allow(clippy::unwrap_used, clippy::expect_used)]

#[cfg(not(feature = "unchecked"))]
use mirt_core::LinkError;
use mirt_core::{Dag, Graph, Node, NodeData, ValidationError};

/// Chain 1 -> 2 -> ... -> n built through the public API.
#[cfg(not(feature = "unchecked"))]
fn chain(n: i64) -> Graph<Dag> {
    let mut g: Graph<Dag> = Graph::new();
    for id in 1..=n {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    for id in 1..n {
        g.link(id, id + 1).unwrap();
    }
    g
}

#[cfg(not(feature = "unchecked"))]
#[test]
fn stale_closure_after_get_mut_no_longer_accepts_a_cycle() {
    // Defect (note 105): fresh closure + get_mut bypass adding 2 -> 3
    // without invalidation → link(3, 1) ACCEPTED the cycle 1->2->3->1 in
    // Graph<Dag> (the stale maps claimed 1 does not reach 3).
    // Fixture: nodes 1, 2, 3 with initial link 1 -> 2, fresh closure, then
    // 2 -> 3 added via get_mut, then link(3, 1).
    let mut g: Graph<Dag> = Graph::new();
    for id in 1..=3 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.try_rebuild_closure().unwrap(); // fresh closure
    // Bypass: add 2 -> 3 through get_mut — now invalidates the closure.
    g.get_mut(2).unwrap().add_child(3);
    g.get_mut(3).unwrap().add_parent(2);
    // link(3, 1) closes the cycle 1 -> 2 -> 3 -> 1: REFUSED with the exact
    // variant, and the graph is left unchanged (validation runs first).
    assert_eq!(g.link(3, 1), Err(LinkError::Cycle));
    assert!(
        !g.has_child(3, 1),
        "refused link leaves the graph unchanged"
    );
    // The hand-edited graph is incoherent (asymmetric 2->3), but no cycle
    // was introduced by the refused link.
    assert!(!g.has_back_edge());
}

#[cfg(not(feature = "unchecked"))]
#[test]
fn add_node_replace_invalidates_desynchronized_maps() {
    // Defect (structural, note 105): add_node replacing an existing id reset
    // only that id's closure entry and left the flag fresh → other nodes'
    // maps stayed authoritative while desynchronized. Observable through
    // link validation: the stale maps over-refused (they claimed 1 reaches 3).
    let mut g = chain(3); // 1 -> 2 -> 3
    g.try_rebuild_closure().unwrap(); // fresh: desc[1] = {2, 3}
    // Replace node 2: its payload (and adjacency) is reset — 2 now lists no
    // children, so in the ACTUAL adjacency 1 reaches only 2, not 3.
    g.add_node(Node::new(2, "replaced"));
    // Old code: desc[1] still {2, 3}, marked fresh → link(3, 1) wrongly
    // REFUSED as a cycle. After the fix: closure stale → BFS fallback → no
    // actual cycle → the link is accepted.
    let result = g.link(3, 1);
    assert!(
        result.is_ok(),
        "no actual cycle exists (1 does not reach 3): link(3,1) must be accepted, got {result:?}"
    );
}

#[cfg(not(feature = "unchecked"))]
#[test]
fn get_mut_payload_only_mutation_also_invalidates() {
    // Plan MR 2 §1: get_mut invalidates conservatively BEFORE returning
    // &mut N, even for a payload-only mutation (a dedicated payload API can
    // optimize this in P1). The flag itself is asserted in-crate
    // (src/model.rs tests); here the behavioral consequence.
    let mut g: Graph<Dag> = Graph::new();
    for id in 1..=3 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.try_rebuild_closure().unwrap();
    g.get_mut(1).unwrap().name = "renamed".to_string(); // payload-only
    g.get_mut(2).unwrap().add_child(3);
    g.get_mut(3).unwrap().add_parent(2);
    assert_eq!(
        g.link(3, 1),
        Err(LinkError::Cycle),
        "cycle must be refused even after a payload-only get_mut"
    );
}

#[test]
fn try_rebuild_closure_refuses_an_incoherent_graph_fail_closed() {
    // P0 MR 2 exit criterion: on an invalid graph the error is returned and
    // no fresh (or partial) closure state is exposed.
    let mut g: Graph<Dag> = Graph::new();
    g.add_node(Node::new(1, "n1"));
    g.add_node(Node::new(2, "n2"));
    // Incoherent (P0 MR 1): symmetric link without a weight entry.
    g.get_mut(1).unwrap().add_child(2);
    g.get_mut(2).unwrap().add_parent(1);
    assert_eq!(
        g.try_rebuild_closure(),
        Err(ValidationError::MissingWeight { from: 1, to: 2 })
    );
    // BFS fallback still answers correctly after the refusal.
    assert!(g.is_ancestor(1, 2));
    // After repairing the graph, the rebuild succeeds (idempotent).
    g.get_mut(1).unwrap().remove_child(2);
    g.get_mut(2).unwrap().remove_parent(1);
    g.link(1, 2).unwrap();
    g.try_rebuild_closure().unwrap();
    g.try_rebuild_closure().unwrap();
    assert!(g.is_ancestor(1, 2));
}

#[cfg(not(feature = "unchecked"))]
#[test]
fn fresh_closure_keeps_refusing_cycles_after_rebuild() {
    // Preservation case: on a valid graph the fresh closure still drives the
    // O(1) cycle checks correctly (here through link validation).
    let mut g = chain(3); // 1 -> 2 -> 3
    g.try_rebuild_closure().unwrap();
    assert_eq!(g.link(3, 1), Err(LinkError::Cycle));
    assert_eq!(g.link(1, 3), Ok(())); // 1 -> 3 shortcut: no cycle under Dag
    g.try_rebuild_closure().unwrap();
    assert_eq!(g.link(3, 1), Err(LinkError::Cycle));
}
