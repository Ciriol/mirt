//! Integration tests for the `petgraph-compat` feature: the petgraph
//! algorithms verified to run on `&Graph` (compile **and** run, against
//! petgraph 0.8.3). This is the executable counterpart of
//! `docs/petgraph-compat.md` — if an algorithm stops compiling or changes
//! behavior, this test fails and the doc table must be updated.
//!
//! Since 2026-12-26 (determinism MR), all mirt iterators follow a canonical
//! sorted order (see the module docs of `src/petgraph_compat.rs`), so the
//! directed algorithms below are deterministic across processes. Algorithms
//! with **undirected semantics** (`greedy_matching`, `bridges`,
//! `dsatur_coloring`, …) are still only smoke-tested here: `&Graph` exposes
//! outgoing neighbors only, which is not a true undirected view — they are
//! excluded from the doc's « verified » table until the dedicated undirected
//! view lands.
//!
//! Two graph shapes are exercised:
//! - **holed / 1-based ids** ({1, 2, 3, 4}): the mirt convention — stable
//!   ids, holes allowed. Algorithms allocating by `node_bound()` or using
//!   hash maps run correctly here.
//! - **compact ids** (0..n, e.g. after `compact_ids()`): required by the
//!   `node_count`-indexed algorithms (`page_rank`, `k_shortest_path`,
//!   `articulation_points`), which may panic otherwise — same sharp edge as
//!   petgraph's own `StableGraph`.

#![cfg(all(feature = "petgraph-compat", not(feature = "unchecked")))]
#![allow(clippy::unwrap_used)]

use mirt_core::constraints::Dag;
use mirt_core::model::{Graph, Node};
use petgraph::algo::*;
use petgraph::visit::{
    EdgeRef, IntoEdgeReferences, IntoEdges, IntoEdgesDirected, IntoNeighbors,
    IntoNeighborsDirected, IntoNodeIdentifiers, IntoNodeReferences, NodeIndexable, NodeRef,
};

/// Weighted DAG, ids 1..=4 (non-compact): 1→2 (1.0), 2→3 (2.0),
/// 1→3 (5.0), 3→4 (1.0). Shortest 1→4 = 4.0 via 1-2-3-4.
fn weighted_holed() -> Graph<Dag, Node, f64> {
    let mut g: Graph<Dag, Node, f64> = Graph::new();
    for (id, name) in [(1, "a"), (2, "b"), (3, "c"), (4, "d")] {
        g.add_node(Node::new(id, name));
    }
    g.link_weighted(1, 2, 1.0).unwrap();
    g.link_weighted(2, 3, 2.0).unwrap();
    g.link_weighted(1, 3, 5.0).unwrap();
    g.link_weighted(3, 4, 1.0).unwrap();
    g
}

/// Same topology with compact ids 0..=3.
fn weighted_compact() -> Graph<Dag, Node, f64> {
    let mut g: Graph<Dag, Node, f64> = Graph::new();
    for (id, name) in [(0, "a"), (1, "b"), (2, "c"), (3, "d")] {
        g.add_node(Node::new(id, name));
    }
    g.link_weighted(0, 1, 1.0).unwrap();
    g.link_weighted(1, 2, 2.0).unwrap();
    g.link_weighted(0, 2, 5.0).unwrap();
    g.link_weighted(2, 3, 1.0).unwrap();
    g
}

#[test]
fn traversal_and_structure_on_holed_graph() {
    let g = weighted_holed();

    let order = toposort(&g, None).expect("DAG");
    assert_eq!(order.len(), 4);
    assert!(!is_cyclic_directed(&g));
    // Undirected projection has a triangle (1-2-3): cycle expected there.
    assert!(is_cyclic_undirected(&g));

    assert!(has_path_connecting(&g, 1, 4, None));
    assert!(!has_path_connecting(&g, 4, 1, None));

    // Acyclic: every node is its own SCC.
    assert_eq!(tarjan_scc(&g).len(), 4);
    assert_eq!(kosaraju_scc(&g).len(), 4);

    let _ = is_bipartite_undirected(&g, 1);

    let dom = dominators::simple_fast(&g, 1);
    assert_eq!(dom.immediate_dominator(4), Some(3));

    let _ = bridges(&g).count();
    // Regression (flake pre-2026-12-26): with unsorted HashMap iteration,
    // `greedy_matching` intermittently returned an empty matching on this
    // graph. Canonical sorted iterators make the result exact and stable:
    // {(1,2), (3,4)} — see `greedy_matching_deterministic_exact` below.
    let m = greedy_matching(&g);
    assert_eq!(m.len(), 2);
    assert_eq!(m.mate(1), Some(2));
    assert_eq!(m.mate(2), Some(1));
    assert_eq!(m.mate(3), Some(4));
    assert_eq!(m.mate(4), Some(3));

    let dot = format!(
        "{:?}",
        petgraph::dot::Dot::with_config(&g, &[petgraph::dot::Config::EdgeNoLabel])
    );
    assert!(dot.contains("digraph"));
}

#[test]
fn node_count_unlocks_all_simple_paths_on_holed_graph() {
    let g = weighted_holed();
    let paths: Vec<Vec<i64>> =
        all_simple_paths::<Vec<i64>, _, std::collections::hash_map::RandomState>(&g, 1, 4, 0, None)
            .collect();
    assert_eq!(paths.len(), 2); // 1-2-3-4 and 1-3-4
}

#[test]
fn into_edges_unlocks_shortest_paths_on_holed_graph() {
    let g = weighted_holed();

    let scores = dijkstra(&g, 1, None, |e| *e.weight());
    assert_eq!(scores.get(&4), Some(&4.0));

    assert_eq!(bidirectional_dijkstra(&g, 1, 4, |e| *e.weight()), Some(4.0));

    let astar_res = astar(&g, 1, |n| n == 4, |e| *e.weight(), |_| 0.0);
    assert_eq!(astar_res.map(|(c, _)| c), Some(4.0));

    let bf = bellman_ford(&g, 1).expect("no negative cycle");
    assert_eq!(bf.distances[g.to_index(4)], 4.0);

    let spfa_res = spfa(&g, 1, |e| *e.weight()).expect("no negative cycle");
    assert_eq!(spfa_res.distances[g.to_index(4)], 4.0);

    assert!(find_negative_cycle(&g, 1).is_none());
}

#[test]
fn into_edges_unlocks_all_pairs_and_structure_on_holed_graph() {
    let g = weighted_holed();

    // All-pairs shortest paths, node_bound-indexed: safe with holes.
    let john = johnson(&g, |e| *e.weight()).expect("no negative cycle");
    assert_eq!(john.get(&(1, 4)), Some(&4.0));
    assert_eq!(john.get(&(2, 4)), Some(&3.0));

    let _mst = min_spanning_tree(&g);
    let _mst_prim = min_spanning_tree_prim(&g);

    let (coloring, _) = dsatur_coloring(&g);
    assert_eq!(coloring.len(), 4);

    let mm = maximum_matching(&g);
    assert!(!mm.is_empty());
}

#[test]
fn node_count_indexed_algorithms_require_compact_ids() {
    // These allocate by node_count() and index by to_index(): they are only
    // correct on compact ids (0..n). Verified here on a compact graph; on a
    // holed/1-based graph they may panic (petgraph sharp edge, same as
    // StableGraph) — see docs/petgraph-compat.md.
    let g = weighted_compact();

    let pr = page_rank(&g, 0.85, 20);
    assert_eq!(pr.len(), 4);
    let sum: f64 = pr.iter().sum();
    assert!((sum - 1.0).abs() < 1e-6);

    let ksp = k_shortest_path(&g, 0, Some(3), 2, |e| *e.weight());
    assert!(!ksp.is_empty());

    let _aps = petgraph::algo::articulation_points::articulation_points(&g);
}

/// Graph built with **deliberately non-sorted insertion order** (nodes added
/// 3,1,4,2; links 3→4, 1→3, 2→4, 1→2) so that raw `HashMap`/insertion order
/// differs from the canonical sorted order — proving the sort is effective,
/// not incidental. Diamond 1→2→4 / 1→3→4 requires `Dag`.
fn unsorted_insertion_dag() -> Graph<Dag, Node, f64> {
    let mut g: Graph<Dag, Node, f64> = Graph::new();
    for (id, name) in [(3, "c"), (1, "a"), (4, "d"), (2, "b")] {
        g.add_node(Node::new(id, name));
    }
    g.link_weighted(3, 4, 1.0).unwrap();
    g.link_weighted(1, 3, 5.0).unwrap();
    g.link_weighted(2, 4, 2.0).unwrap();
    g.link_weighted(1, 2, 1.0).unwrap();
    g
}

/// Canonical iterator order contract (module docs of `src/petgraph_compat.rs`):
/// every public iterator yields items sorted, independent of insertion order
/// and of the per-process `HashMap` seed.
#[test]
fn iterator_order_contract_canonical() {
    let g = unsorted_insertion_dag();

    // Node ids: ascending, despite insertion order 3,1,4,2.
    let ids: Vec<i64> = (&g).node_identifiers().collect();
    assert_eq!(ids, vec![1, 2, 3, 4]);

    // Node references: ascending id.
    let ref_ids: Vec<i64> = (&g).node_references().map(|r| r.id()).collect();
    assert_eq!(ref_ids, vec![1, 2, 3, 4]);

    // Edge references: lexicographic (source, target).
    let edge_pairs: Vec<(i64, i64)> = (&g)
        .edge_references()
        .map(|e| (e.source(), e.target()))
        .collect();
    assert_eq!(edge_pairs, vec![(1, 2), (1, 3), (2, 4), (3, 4)]);

    // Neighbors: ascending child id (raw insertion order was [3, 2]).
    let n1: Vec<i64> = (&g).neighbors(1).collect();
    assert_eq!(n1, vec![2, 3]);
    let n1_out: Vec<i64> = (&g)
        .neighbors_directed(1, petgraph::Direction::Outgoing)
        .collect();
    assert_eq!(n1_out, vec![2, 3]);
    // Incoming: ascending parent id (raw insertion order was [3, 2]).
    let n4_in: Vec<i64> = (&g)
        .neighbors_directed(4, petgraph::Direction::Incoming)
        .collect();
    assert_eq!(n4_in, vec![2, 3]);
    let n2_in: Vec<i64> = (&g)
        .neighbors_directed(2, petgraph::Direction::Incoming)
        .collect();
    assert_eq!(n2_in, vec![1]);

    // Edges: ascending target (outgoing) / ascending source (incoming),
    // with weights preserved.
    let e1: Vec<(i64, f64)> = (&g).edges(1).map(|e| (e.target(), *e.weight())).collect();
    assert_eq!(e1, vec![(2, 1.0), (3, 5.0)]);
    let e4_in: Vec<(i64, f64)> = (&g)
        .edges_directed(4, petgraph::Direction::Incoming)
        .map(|e| (e.source(), *e.weight()))
        .collect();
    assert_eq!(e4_in, vec![(2, 2.0), (3, 1.0)]);

    // Best-effort semantics preserved: unknown nodes yield empty iterators.
    assert_eq!((&g).neighbors(99).count(), 0);
    assert_eq!((&g).edges(99).count(), 0);
    assert_eq!((&g).node_identifiers().count(), 4);
}

/// `NodeIndexable` roundtrip on the existing (holed, 1-based) perimeter:
/// `from_index(to_index(id)) == id` and `to_index(id) < node_bound()`.
#[test]
fn node_indexable_roundtrip_on_holed_graph() {
    let g = weighted_holed();
    for id in [1, 2, 3, 4] {
        assert_eq!(g.from_index(g.to_index(id)), id);
        assert!(g.to_index(id) < g.node_bound());
    }
    // node_bound = max id + 1 = 5, not the node count (4).
    assert_eq!(g.node_bound(), 5);
}

/// Directed non-regression + repeatability: sorting the iterators must not
/// change directed results, and repeated runs must give identical output.
#[test]
fn directed_algorithms_unchanged_and_repeatable() {
    let g = weighted_holed();

    // toposort: valid (parent before child) and identical across runs.
    let first = toposort(&g, None).expect("DAG");
    let pos: std::collections::HashMap<i64, usize> =
        first.iter().enumerate().map(|(i, &n)| (n, i)).collect();
    assert!(pos[&1] < pos[&2] && pos[&2] < pos[&3] && pos[&3] < pos[&4]);
    assert!(pos[&1] < pos[&3]);
    for _ in 0..20 {
        assert_eq!(toposort(&g, None).expect("DAG"), first);
    }

    // Reachability, directed semantics conserved.
    assert!(has_path_connecting(&g, 1, 4, None));
    assert!(!has_path_connecting(&g, 4, 1, None));
    assert!(has_path_connecting(&g, 2, 4, None));
    assert!(!has_path_connecting(&g, 4, 2, None));

    // SCC: acyclic → one SCC per node, both algorithms.
    assert_eq!(tarjan_scc(&g).len(), 4);
    assert_eq!(kosaraju_scc(&g).len(), 4);

    // Dominators from root 1: idom(4) = 3, idom(3) = 1, idom(2) = 1.
    let dom = dominators::simple_fast(&g, 1);
    assert_eq!(dom.immediate_dominator(4), Some(3));
    assert_eq!(dom.immediate_dominator(3), Some(1));
    assert_eq!(dom.immediate_dominator(2), Some(1));

    // Dijkstra: shortest 1→4 = 4.0 via 1-2-3-4 (direct 1→3 is 5.0).
    let scores = dijkstra(&g, 1, None, |e| *e.weight());
    assert_eq!(scores.get(&4), Some(&4.0));
    assert_eq!(scores.get(&3), Some(&3.0));
    assert_eq!(scores.get(&2), Some(&1.0));
}

/// Flake regression: `greedy_matching` on `weighted_holed()` intermittently
/// returned an empty matching before the iterators were sorted (HashMap order
/// visiting sinks first). Now the result is exact and stable across repeated
/// in-process runs; cross-process determinism is covered by running this
/// whole suite many times (each run is a fresh process with a fresh hash
/// seed) — see the MR description.
#[test]
fn greedy_matching_deterministic_exact() {
    let g = weighted_holed();
    for _ in 0..50 {
        let m = greedy_matching(&g);
        assert_eq!(m.len(), 2);
        assert_eq!(m.mate(1), Some(2));
        assert_eq!(m.mate(2), Some(1));
        assert_eq!(m.mate(3), Some(4));
        assert_eq!(m.mate(4), Some(3));
        // Valid matching: mates are symmetric and connected by a real edge.
        for a in [1, 2, 3, 4] {
            if let Some(b) = m.mate(a) {
                assert_eq!(m.mate(b), Some(a));
                assert!(m.contains_edge(a, b) || m.contains_edge(b, a));
            }
        }
    }
}
