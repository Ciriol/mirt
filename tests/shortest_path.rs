//! Regression tests for the 2026-12-29 review of `src/shortest_path.rs`
//! (lot 20, constats P2 « résultats faux »).
//!
//! - **P2-1** — `astar` : the heap key was `Reverse(cost.to_bits())`, which
//!   reverses the order on negative `f64`. An *admissible* heuristic may be
//!   negative away from the goal (`h(n) <=` true remaining cost,
//!   `h(goal) = 0`), and with such an `h` A* could settle the goal through a
//!   suboptimal path. Pinned by
//!   [`astar_admissible_negative_heuristic_stays_optimal`].
//! - **P2-2** — `dag_longest_path*` had no `is_finite` filter, so a missing
//!   weight rendered `+inf` by the documented closure produced an infinite
//!   « longest path » — incoherent with `dijkstra`/`astar` (which skip
//!   non-finite costs) and with `dag_longest_path_weighted` on a weightless
//!   link. Pinned by the `non_finite_cost_*` tests below: non-finite costs
//!   (including NaN) are ignored, fail-closed, exactly like
//!   `dijkstra`/`astar`.
//!
//! Written first against the unfixed code (phase 0 of the batch protocol):
//! every test in this file FAILED on the pre-fix `master` (values recorded
//! in the MR description), and passes after the fix.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::constraints::Dag;
use mirt_core::model::{Graph, Node};

/// P2-1 fixture: 1 -> 2 (10), 1 -> 3 (1), 3 -> 2 (1). The optimal cost from
/// 1 to 2 is 2 via [1, 3, 2]; the direct link costs 10.
fn astar_fixture() -> Graph<Dag, Node, f64> {
    let mut g: Graph<Dag, Node, f64> = Graph::new();
    for id in [1, 2, 3] {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link_weighted(1, 2, 10.0).unwrap();
    g.link_weighted(1, 3, 1.0).unwrap();
    g.link_weighted(3, 2, 1.0).unwrap();
    g
}

/// P2-1 — A* with an admissible heuristic that is **negative** away from the
/// goal (`h(2) = 0`, `h(1) = h(3) = -5.0`; admissible since the true
/// remaining cost is 2 from node 1 and 1 from node 3, and `-5 <=` both).
///
/// Pre-fix: `key()` = `Reverse(to_bits())` sorts `-4.0` (f = 1 - 5, the node
/// 3 entry) *above* `10.0` (the node 2 entry), so the goal 2 is popped
/// first with `dist[2] = 10` and the search returns the suboptimal
/// `[1, 2]`. Post-fix: the key is monotone over all `f64`, node 3 is
/// expanded first, `dist[2]` is improved to 2, and the result is
/// `([1, 3, 2], 2.0)`.
#[test]
fn astar_admissible_negative_heuristic_stays_optimal() {
    let g = astar_fixture();
    let cost = |a: i64, b: i64| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY);
    let h = |n: i64| if n == 2 { 0.0 } else { -5.0 };
    let sp = g.astar(1, 2, cost, h).unwrap();
    assert_eq!(sp.dist[&2], 2.0, "P2-1: optimal cost 1->3->2 is 2, not 10");
    assert_eq!(sp.dist[&3], 1.0);
    assert_eq!(sp.path_to(1, 2), Some(vec![1, 3, 2]));
}

/// P2-1 preservation — with a zero heuristic A* is plain Dijkstra; result
/// unchanged by the key fix (also covered by the unit tests in
/// `src/shortest_path.rs`).
#[test]
fn astar_zero_heuristic_matches_dijkstra() {
    let g = astar_fixture();
    let cost = |a: i64, b: i64| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY);
    let sp_a = g.astar(1, 2, cost, |_| 0.0).unwrap();
    let sp_d = g.dijkstra(1, Some(2), cost);
    assert_eq!(sp_a.dist[&2], 2.0);
    assert_eq!(sp_a.dist, sp_d.dist);
    assert_eq!(sp_a.path_to(1, 2), Some(vec![1, 3, 2]));
}

/// P2-2 fixture: 1 -> 2 (5.0) and a second link 1 -> 3 whose cost the
/// closure renders `+inf` (the documented `unwrap_or(f64::INFINITY)`
/// pattern for a missing weight).
fn inf_closure_fixture() -> Graph<Dag, Node, f64> {
    let mut g: Graph<Dag, Node, f64> = Graph::new();
    for id in [1, 2, 3] {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link_weighted(1, 2, 5.0).unwrap();
    g.link_weighted(1, 3, 1.0).unwrap();
    g
}

/// P2-2 — `dag_longest_path` must ignore a non-finite link cost (fail-closed,
/// like `dijkstra`/`astar`) instead of returning an infinite « longest
/// path ». Pre-fix: `Some(([1, 3], +inf))`. Post-fix: `Some(([1, 2], 5.0))`.
#[test]
fn non_finite_cost_ignored_by_dag_longest_path() {
    let g = inf_closure_fixture();
    // (1, 3) has a stored weight of 1.0 but the closure renders it +inf,
    // simulating a missing weight through the documented closure pattern.
    let cost = |a: i64, b: i64| {
        if (a, b) == (1, 3) {
            f64::INFINITY
        } else {
            g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY)
        }
    };
    let (path, total) = g.dag_longest_path(Some(1), cost).unwrap();
    assert!(
        total.is_finite(),
        "P2-2: no infinite longest path, got {total}"
    );
    assert_eq!(path, vec![1, 2]);
    assert_eq!(total, 5.0);

    let (path, total) = g.dag_longest_path(None, cost).unwrap();
    assert!(total.is_finite(), "P2-2 (global): got {total}");
    assert_eq!(path, vec![1, 2]);
    assert_eq!(total, 5.0);
}

/// P2-2 — same contract for `dag_longest_path_length`.
/// Pre-fix: `Some(+inf)`. Post-fix: `Some(5.0)`.
#[test]
fn non_finite_cost_ignored_by_dag_longest_path_length() {
    let g = inf_closure_fixture();
    let cost = |a: i64, b: i64| {
        if (a, b) == (1, 3) {
            f64::INFINITY
        } else {
            g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY)
        }
    };
    let total = g.dag_longest_path_length(Some(1), cost).unwrap();
    assert_eq!(total, 5.0, "P2-2: non-finite cost must be skipped");
    assert_eq!(g.dag_longest_path_length(None, cost), Some(5.0));
}

/// P2-2 — same contract for `dag_longest_path_weighted` with a **stored**
/// `+inf` weight (a real link whose weight entry is non-finite).
/// Pre-fix: `Some(([1, 3], +inf))`. Post-fix: `Some(([1, 2], 5.0))`.
#[test]
fn non_finite_stored_weight_ignored_by_dag_longest_path_weighted() {
    let mut g: Graph<Dag, Node, f64> = Graph::new();
    for id in [1, 2, 3] {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link_weighted(1, 2, 5.0).unwrap();
    g.link_weighted(1, 3, f64::INFINITY).unwrap(); // stored non-finite weight
    let (path, total) = g.dag_longest_path_weighted(Some(1)).unwrap();
    assert!(total.is_finite(), "P2-2 weighted: got {total}");
    assert_eq!(path, vec![1, 2]);
    assert_eq!(total, 5.0);
    let (path, total) = g.dag_longest_path_weighted(None).unwrap();
    assert_eq!(path, vec![1, 2]);
    assert_eq!(total, 5.0);
}

/// P2-2 contract decision — NaN is non-finite, so it is ignored too
/// (consistent with `dijkstra`/`astar`); the result stays deterministic.
/// Pre-fix: NaN won the max (`Some(NaN)`, probe D1c). Post-fix: `Some(0.0)`
/// (only the start entry, cost 0, remains).
#[test]
fn nan_cost_ignored_by_dag_longest_path_family() {
    let g = inf_closure_fixture();
    let nan = |_a: i64, _b: i64| f64::NAN;
    assert_eq!(g.dag_longest_path_length(Some(1), nan), Some(0.0));
    let (path, total) = g.dag_longest_path(Some(1), nan).unwrap();
    assert_eq!(path, vec![1]);
    assert_eq!(total, 0.0);
}

/// P2-2 preservation — finite costs (including negative ones, allowed in a
/// DAG) behave exactly as before.
#[test]
fn finite_costs_still_drive_dag_longest_path() {
    let mut g: Graph<Dag, Node, f64> = Graph::new();
    for id in [1, 2, 3, 4] {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link_weighted(1, 2, 2.0).unwrap();
    g.link_weighted(1, 3, 5.0).unwrap();
    g.link_weighted(2, 4, -10.0).unwrap();
    g.link_weighted(3, 4, 1.0).unwrap();
    let cost = |a: i64, b: i64| g.edge_weight(a, b).copied().unwrap_or(f64::NEG_INFINITY);
    let (path, total) = g.dag_longest_path(Some(1), cost).unwrap();
    assert_eq!(path, vec![1, 3, 4]);
    assert_eq!(total, 6.0);
    assert_eq!(g.dag_longest_path_length(None, cost), Some(6.0));
    let (path_w, total_w) = g.dag_longest_path_weighted(Some(1)).unwrap();
    assert_eq!(path_w, vec![1, 3, 4]);
    assert_eq!(total_w, 6.0);
}
