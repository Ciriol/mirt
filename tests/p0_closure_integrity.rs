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
//! as tests/validation.rs. Since chantier A2 (note 126) the probes that
//! hand-edit the adjacency through a bypass live in `src/model.rs` unit tests
//! (`closure_characterization_tests`, built through `adj_mut_raw`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

#[cfg(not(feature = "unchecked"))]
use mirt_core::LinkError;
#[cfg(not(feature = "unchecked"))]
use mirt_core::{Dag, Graph, Node};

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
