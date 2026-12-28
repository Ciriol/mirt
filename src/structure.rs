//! Structural measures on the **undirected projection** of the graph:
//! k-core decomposition and clustering coefficients.
//!
//! All measures ignore edge direction (see `src/projection.rs` for the
//! shared projection semantics: in a DAG the projection is a simple graph,
//! each directed edge contributing exactly one undirected edge). This
//! matches networkx/igraph conventions for these measures, which are
//! defined on undirected graphs.
//!
//! Refs: Batagelj & Zaversnik, "An O(m) Algorithm for Cores Decomposition of
//! Networks", 2003 (k-core); Watts & Strogatz, "Collective dynamics of
//! 'small-world' networks", *Nature* 393, 1998 (clustering coefficient);
//! networkx `core_number` / `clustering` / `transitivity`.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use crate::constraints::Constraints;
use crate::index::IndexType;
use crate::model::{Graph, NodeData};
use crate::projection::UndirectedProjection;

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Core number of every node on the undirected projection: the largest
    /// `k` such that the node belongs to the `k`-core (the maximal subgraph
    /// where every node has degree ≥ `k`).
    ///
    /// Computed by min-degree elimination with a lazy binary heap
    /// (O((V+E) log V)); when a node is removed its core number is the max
    /// of its degree at removal and the core numbers of its already-removed
    /// neighbors (the standard correction, e.g. the middle node of a path
    /// keeps core number 1). Best-effort on incoherent graphs (dangling
    /// children skipped by the projection, no panic).
    pub fn core_number(&self) -> HashMap<Ix, usize> {
        let proj = UndirectedProjection::of(self);
        let mut deg: HashMap<Ix, usize> = proj.nodes().map(|&v| (v, proj.degree(&v))).collect();
        let mut heap: BinaryHeap<Reverse<(usize, Ix)>> =
            deg.iter().map(|(&v, &d)| Reverse((d, v))).collect();
        let mut core: HashMap<Ix, usize> = HashMap::new();
        let mut removed: HashSet<Ix> = HashSet::new();
        while let Some(Reverse((d, v))) = heap.pop() {
            // skip stale heap entries and already-removed nodes
            if removed.contains(&v) || deg.get(&v) != Some(&d) {
                continue;
            }
            removed.insert(v);
            let mut c = d;
            if let Some(nb) = proj.neighbors(&v) {
                for &u in nb {
                    if removed.contains(&u) {
                        if let Some(&cu) = core.get(&u) {
                            c = c.max(cu);
                        }
                    } else if let Some(e) = deg.get_mut(&u) {
                        *e -= 1;
                        let nd = *e;
                        heap.push(Reverse((nd, u)));
                    }
                }
            }
            core.insert(v, c);
        }
        core
    }

    /// Degeneracy of the undirected projection: the maximum core number
    /// (0 for empty or edgeless graphs). Also the smallest `k` such that
    /// every subgraph has a node of degree ≤ `k`.
    pub fn degeneracy(&self) -> usize {
        self.core_number().values().copied().max().unwrap_or(0)
    }

    /// Local clustering coefficient of every node on the undirected
    /// projection: `2 * T_v / (d_v * (d_v - 1))` where `T_v` is the number
    /// of edges among the neighbors of `v` (triangles containing `v`) and
    /// `d_v` its degree. Nodes with degree < 2 score 0 (networkx
    /// convention). Best-effort on incoherent graphs, no panic.
    pub fn clustering_coefficient(&self) -> HashMap<Ix, f64> {
        let proj = UndirectedProjection::of(self);
        let mut out: HashMap<Ix, f64> = proj.nodes().map(|&v| (v, 0.0)).collect();
        for &v in proj.nodes() {
            let d = proj.degree(&v);
            if d < 2 {
                continue;
            }
            // T_v: each triangle {v, u, w} is seen twice (from u and from w)
            let mut twice_t: usize = 0;
            if let Some(nb) = proj.neighbors(&v) {
                for &u in nb {
                    twice_t += proj.common_neighbors(&u, &v);
                }
            }
            let t = twice_t / 2;
            out.insert(v, 2.0 * t as f64 / (d * (d - 1)) as f64);
        }
        out
    }

    /// Global transitivity (clustering coefficient) of the undirected
    /// projection: `3 * #triangles / #connected_triples`, where connected
    /// triples are paths of length 2 (`sum_v d_v*(d_v-1)/2`). Returns 0.0
    /// when there is no connected triple (networkx convention).
    pub fn transitivity(&self) -> f64 {
        let proj = UndirectedProjection::of(self);
        // #triangles: each triangle is counted once per edge (3 edges), via
        // common neighbors; sum over edges counted once (a < b).
        let mut triple_edges: usize = 0; // = 3 * #triangles
        let mut triads: usize = 0;
        for &a in proj.nodes() {
            let d = proj.degree(&a);
            triads += d * (d.saturating_sub(1)) / 2;
            if let Some(nb) = proj.neighbors(&a) {
                for &b in nb {
                    if a < b {
                        triple_edges += proj.common_neighbors(&a, &b);
                    }
                }
            }
        }
        if triads == 0 {
            return 0.0;
        }
        triple_edges as f64 / triads as f64
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)] // test code may expect (F7, MR-4)
mod tests {
    use super::*;
    use crate::constraints::Dag;
    use crate::model::Node;
    use crate::random::random_dag;

    fn graph(edges: &[(i64, i64)], n: i64) -> Graph<Dag, Node, (), i64> {
        let mut g: Graph<Dag, Node, (), i64> = Graph::new();
        for id in 1..=n {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        for &(a, b) in edges {
            g.link(a, b).expect("valid dag link");
        }
        g
    }

    #[test]
    fn core_number_known_graphs() {
        // path: every node has core number 1 (2-core is empty)
        let g = graph(&[(1, 2), (2, 3)], 3);
        let c = g.core_number();
        assert_eq!(c[&1], 1);
        assert_eq!(c[&2], 1); // the max-with-removed-neighbors correction
        assert_eq!(c[&3], 1);
        assert_eq!(g.degeneracy(), 1);

        // triangle projection (1→2, 2→3, 1→3): all core 2
        let g = graph(&[(1, 2), (2, 3), (1, 3)], 3);
        let c = g.core_number();
        assert!(c.values().all(|&v| v == 2));
        assert_eq!(g.degeneracy(), 2);

        // outward star: all core 1
        let g = graph(&[(1, 2), (1, 3), (1, 4)], 4);
        let c = g.core_number();
        assert!(c.values().all(|&v| v == 1));
        assert_eq!(g.degeneracy(), 1);

        // K4 projection (all i→j, i<j): all core 3
        let g = graph(&[(1, 2), (1, 3), (1, 4), (2, 3), (2, 4), (3, 4)], 4);
        let c = g.core_number();
        assert!(c.values().all(|&v| v == 3));
        assert_eq!(g.degeneracy(), 3);
    }

    #[test]
    fn core_number_empty_and_singleton() {
        let g: Graph<Dag, Node, (), i64> = Graph::new();
        assert!(g.core_number().is_empty());
        assert_eq!(g.degeneracy(), 0);
        let g = graph(&[], 2);
        assert!(g.core_number().values().all(|&v| v == 0));
        assert_eq!(g.degeneracy(), 0);
    }

    #[test]
    fn clustering_known_graphs() {
        // triangle projection: every node has C = 1
        let g = graph(&[(1, 2), (2, 3), (1, 3)], 3);
        let c = g.clustering_coefficient();
        assert!(c.values().all(|&v| (v - 1.0).abs() < 1e-12));
        assert!((g.transitivity() - 1.0).abs() < 1e-12);

        // path: no triangle, all C = 0, transitivity 0
        let g = graph(&[(1, 2), (2, 3)], 3);
        let c = g.clustering_coefficient();
        assert!(c.values().all(|&v| v == 0.0));
        assert_eq!(g.transitivity(), 0.0);

        // star: center has degree 3 but no edges among neighbors → C = 0
        let g = graph(&[(1, 2), (1, 3), (1, 4)], 4);
        let c = g.clustering_coefficient();
        assert!(c.values().all(|&v| v == 0.0));
        assert_eq!(g.transitivity(), 0.0);

        // K4 projection: C = 1 everywhere, transitivity 1
        let g = graph(&[(1, 2), (1, 3), (1, 4), (2, 3), (2, 4), (3, 4)], 4);
        let c = g.clustering_coefficient();
        assert!(c.values().all(|&v| (v - 1.0).abs() < 1e-12));
        assert!((g.transitivity() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn clustering_mixed_graph_known_values() {
        // triangle {1,2,3} plus a pendant 3→4: node 3 has degree 3 with one
        // edge among its neighbors ({1,2}) → C_3 = 2*1/(3*2) = 1/3;
        // nodes 1, 2 have degree 2 with one neighbor-edge → C = 1;
        // node 4 has degree 1 → C = 0. Triangles = 1, triads = 1+1+3+0 = 5
        // → transitivity = 3/5.
        let g = graph(&[(1, 2), (2, 3), (1, 3), (3, 4)], 4);
        let c = g.clustering_coefficient();
        assert!((c[&1] - 1.0).abs() < 1e-12);
        assert!((c[&2] - 1.0).abs() < 1e-12);
        assert!((c[&3] - 1.0 / 3.0).abs() < 1e-12);
        assert_eq!(c[&4], 0.0);
        assert!((g.transitivity() - 3.0 / 5.0).abs() < 1e-12);
    }

    #[test]
    fn clustering_empty_and_singleton() {
        let g: Graph<Dag, Node, (), i64> = Graph::new();
        assert!(g.clustering_coefficient().is_empty());
        assert_eq!(g.transitivity(), 0.0);
        let g = graph(&[], 2);
        assert!(g.clustering_coefficient().values().all(|&v| v == 0.0));
        assert_eq!(g.transitivity(), 0.0);
    }

    /// Naive k-core membership: iteratively prune nodes with degree < k in
    /// the induced subgraph until stable; `v` is in the k-core iff it
    /// survives. Independent code path from the heap elimination.
    fn naive_in_k_core(g: &Graph<Dag, Node, (), i64>, k: usize) -> HashSet<i64> {
        let proj = UndirectedProjection::of(g);
        let mut alive: HashSet<i64> = proj.nodes().copied().collect();
        loop {
            let to_remove: Vec<i64> = alive
                .iter()
                .copied()
                .filter(|&v| {
                    proj.neighbors(&v)
                        .map(|nb| nb.iter().filter(|u| alive.contains(u)).count())
                        .unwrap_or(0)
                        < k
                })
                .collect();
            if to_remove.is_empty() {
                break;
            }
            for v in to_remove {
                alive.remove(&v);
            }
        }
        alive
    }

    /// Naive triangle count per node and global, by triple enumeration.
    fn naive_triangles(g: &Graph<Dag, Node, (), i64>) -> (HashMap<i64, usize>, usize) {
        let proj = UndirectedProjection::of(g);
        let has_edge = |a: &i64, b: &i64| proj.neighbors(a).is_some_and(|s| s.contains(b));
        let ids: Vec<i64> = proj.nodes().copied().collect();
        let mut per_node: HashMap<i64, usize> = ids.iter().map(|&v| (v, 0)).collect();
        let mut total = 0;
        for i in 0..ids.len() {
            for j in (i + 1)..ids.len() {
                for l in (j + 1)..ids.len() {
                    let (a, b, c) = (ids[i], ids[j], ids[l]);
                    if has_edge(&a, &b) && has_edge(&b, &c) && has_edge(&a, &c) {
                        total += 1;
                        for &v in &[a, b, c] {
                            *per_node.get_mut(&v).expect("node in map") += 1;
                        }
                    }
                }
            }
        }
        (per_node, total)
    }

    #[test]
    fn core_number_matches_naive_on_random_dags() {
        for seed in 1..=8u64 {
            let g: Graph<Dag, Node, (), i64> = random_dag(10, 0.3, seed);
            let fast = g.core_number();
            let max_deg = fast.values().copied().max().unwrap_or(0);
            for (&v, &c) in &fast {
                // naive: largest k whose k-core contains v
                let mut expected = 0;
                for k in 1..=max_deg.max(1) {
                    if naive_in_k_core(&g, k).contains(&v) {
                        expected = k;
                    }
                }
                assert_eq!(
                    c, expected,
                    "seed {seed} node {v}: core {c} != naive {expected}"
                );
            }
            assert_eq!(g.degeneracy(), fast.values().copied().max().unwrap_or(0));
        }
    }

    #[test]
    fn clustering_matches_naive_on_random_dags() {
        for seed in 1..=8u64 {
            let g: Graph<Dag, Node, (), i64> = random_dag(10, 0.3, seed);
            let proj = UndirectedProjection::of(&g);
            let (naive_t, naive_total) = naive_triangles(&g);
            let fast = g.clustering_coefficient();
            for (&v, &c) in &fast {
                let d = proj.degree(&v);
                let expected = if d < 2 {
                    0.0
                } else {
                    2.0 * naive_t[&v] as f64 / (d * (d - 1)) as f64
                };
                assert!(
                    (c - expected).abs() < 1e-9,
                    "seed {seed} node {v}: clustering {c} != naive {expected}"
                );
            }
            // naive transitivity: 3 * triangles / triads
            let triads: usize = proj
                .nodes()
                .map(|&v| {
                    let d = proj.degree(&v);
                    d * d.saturating_sub(1) / 2
                })
                .sum();
            let expected_t = if triads == 0 {
                0.0
            } else {
                3.0 * naive_total as f64 / triads as f64
            };
            assert!(
                (g.transitivity() - expected_t).abs() < 1e-9,
                "seed {seed}: transitivity {} != naive {expected_t}",
                g.transitivity()
            );
        }
    }
}
