//! Integration tests for the `petgraph-compat` feature: the petgraph
//! algorithms verified to run on `&Graph` (compile **and** run, against
//! petgraph 0.8.3). This is the executable counterpart of
//! `docs/petgraph-compat.md` — if an algorithm stops compiling or changes
//! behavior, this test fails and the doc table must be updated.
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
use petgraph::visit::{EdgeRef, NodeIndexable};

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
    let m = greedy_matching(&g);
    assert!(!m.is_empty());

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
