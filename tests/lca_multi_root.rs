//! Multi-root multitree and LCA uniqueness (issue plan 2026-12-29).
//!
//! `Multitree` allows several roots (`constraints.rs`), and unique paths are only
//! guaranteed between **comparable** nodes (no diamond, Kirsh CHI'94). With
//! several roots, two nodes can have several incomparable lowest common
//! ancestors: in `1→3, 1→4, 2→3, 2→4` (a valid multitree — no common ancestor
//! of 1 and 2, hence no diamond), both 1 and 2 are minimal common ancestors of
//! 3 and 4.
//!
//! Contract pinned here:
//! - `lowest_common_ancestors(3, 4) == [1, 2]` (the full set, sorted);
//! - `lowest_common_ancestor(3, 4)` is **deterministic**: the smallest-id LCA,
//!   i.e. `lowest_common_ancestors(a, b).first()` (option B — before the fix it
//!   returned the first LCA found by the upward BFS, which depends on the link
//!   insertion order: this test adds the `2→*` links first, so the old code
//!   returned `Some(2)`).
//!
//! Single-root control: with one root per component the LCA is unique and both
//! APIs agree.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::constraints::{Dag, Multitree};
use mirt_core::model::{Graph, Node};

fn build_multi_root() -> Graph<Multitree> {
    // Insertion order matters: 2's links first, so the old BFS-first LCA
    // implementation returns Some(2), not Some(1).
    let mut g: Graph<Multitree> = Graph::new();
    for id in [1, 2, 3, 4] {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(2, 3).unwrap();
    g.link(2, 4).unwrap();
    g.link(1, 3).unwrap();
    g.link(1, 4).unwrap();
    g
}

#[test]
fn multi_root_graph_is_a_valid_multitree() {
    let g = build_multi_root();
    assert!(g.check_invariants().is_empty());
    assert!(!g.has_diamond());
    // Unique path between comparable nodes (here: the direct edge).
    assert_eq!(g.paths_between(1, 3).len(), 1);
    assert_eq!(g.paths_between(2, 4).len(), 1);
}

#[test]
fn plural_lca_lists_all_incomparable_lcas() {
    let g = build_multi_root();
    assert_eq!(g.lowest_common_ancestors(3, 4), vec![1, 2]);
    assert_eq!(g.lowest_common_ancestors(1, 2), Vec::<i64>::new()); // incomparable
}

#[test]
fn singular_lca_is_deterministic_smallest_id() {
    let g = build_multi_root();
    // Option B contract: smallest-id LCA, consistent with the plural API.
    assert_eq!(g.lowest_common_ancestor(3, 4), Some(1));
    assert_eq!(
        g.lowest_common_ancestor(3, 4),
        g.lowest_common_ancestors(3, 4).first().copied()
    );
}

#[test]
fn single_root_lca_is_unique() {
    // Control: one root per component — LCA unique, both APIs agree.
    let mut g: Graph<Multitree> = Graph::new();
    for id in [1, 2, 3] {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.link(1, 3).unwrap();
    assert_eq!(g.lowest_common_ancestor(2, 3), Some(1));
    assert_eq!(g.lowest_common_ancestors(2, 3), vec![1]);
}

#[test]
fn dag_diamond_uses_plural_api() {
    // Control: a real diamond is rejected by Multitree, accepted by Dag; only the
    // plural API is available there (no `C: UniquePath` bound).
    let mut g: Graph<Dag> = Graph::new();
    for id in [1, 2, 3, 4] {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.link(1, 3).unwrap();
    g.link(2, 4).unwrap();
    g.link(3, 4).unwrap();
    assert!(g.has_diamond());
    assert_eq!(g.lowest_common_ancestors(2, 3), vec![1]);
    assert_eq!(g.lowest_common_ancestors(4, 4), vec![4]);
}

fn build_asymmetric_multi_root() -> Graph<Multitree> {
    // 1 → 2 → 4 ; 3 → 4 ; 1 → 5 ; 3 → 5.
    // LCAs of (5, 4) = {1, 3}, incomparable, at **different** BFS depths from
    // 4 (3 at depth 1 via 3→4, 1 at depth 2 via 1→2→4): the old level-order
    // BFS returned Some(3) (first level hit), violating the smallest-id
    // contract (Some(1)).
    let mut g: Graph<Multitree> = Graph::new();
    for id in [1, 2, 3, 4, 5] {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.link(2, 4).unwrap();
    g.link(3, 4).unwrap();
    g.link(1, 5).unwrap();
    g.link(3, 5).unwrap();
    g
}

#[test]
fn asymmetric_multi_root_graph_is_a_valid_multitree() {
    let g = build_asymmetric_multi_root();
    assert!(g.check_invariants().is_empty());
    assert!(!g.has_diamond());
    // Unique path between comparable nodes.
    assert_eq!(g.paths_between(1, 4).len(), 1);
    assert_eq!(g.paths_between(3, 5).len(), 1);
}

#[test]
fn singular_lca_smallest_id_across_bfs_depths() {
    let g = build_asymmetric_multi_root();
    // Common ancestors of (5, 4): {1, 3}, incomparable → both are LCAs.
    assert_eq!(g.lowest_common_ancestors(5, 4), vec![1, 3]);
    // Contract: smallest-id LCA, consistent with the plural API — even though
    // 3 sits at BFS depth 1 from 4 and 1 at depth 2.
    assert_eq!(g.lowest_common_ancestor(5, 4), Some(1));
    assert_eq!(
        g.lowest_common_ancestor(5, 4),
        g.lowest_common_ancestors(5, 4).first().copied()
    );
    // Symmetric query: same contract from the other side.
    assert_eq!(g.lowest_common_ancestor(4, 5), Some(1));
}
