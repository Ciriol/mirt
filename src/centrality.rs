//! Betweenness centrality on a constrained multitree/DAG (Brandes' algorithm).
//!
//! The betweenness centrality of a node `v` sums, over all ordered pairs
//! `(s, t)` with `s != v != t`, the fraction of shortest paths from `s` to
//! `t` that pass through `v`. It highlights the nodes that concentrate
//! traffic — bottlenecks in a network, hubs in a knowledge graph, critical
//! intermediaries in a task plan.
//!
//! The implementation is Brandes' O(V·E) algorithm for **unweighted**
//! directed graphs: a BFS from every source counts shortest paths and
//! predecessors, then dependencies are accumulated in reverse BFS order.
//! It works on any [`Graph`]; mirt graphs are acyclic by construction,
//! which keeps the BFS simple, but the algorithm itself is general.
//!
//! Refs: Brandes, "A Faster Algorithm for Betweenness Centrality",
//! *Journal of Mathematical Sociology* 25(2), 2001; networkx
//! `betweenness_centrality`; igraph `betweenness`.

use std::collections::{HashMap, VecDeque};

use crate::constraints::Constraints;
use crate::index::IndexType;
use crate::model::{Graph, NodeData};

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Betweenness centrality of every node (raw scores, directed semantics).
    ///
    /// For each ordered pair `(s, t)`, every shortest `s→t` path contributes
    /// `1 / (number of shortest s→t paths)` to each of its intermediate
    /// nodes. Endpoints never score. Returns a map node id → score;
    /// zero-scoring nodes are included.
    ///
    /// Complexity: O(V·E) time, O(V + E) auxiliary memory per source.
    /// Best-effort on incoherent graphs (dangling children are skipped,
    /// no panic).
    pub fn betweenness_centrality(&self) -> HashMap<Ix, f64> {
        let ids = self.all_ids();
        let mut bc: HashMap<Ix, f64> = ids.iter().map(|&id| (id, 0.0)).collect();
        for &s in &ids {
            self.accumulate_from(s, &mut bc);
        }
        bc
    }

    /// Normalized betweenness centrality (directed semantics): raw scores
    /// divided by `(n-1)(n-2)`, the maximum possible sum for a directed
    /// graph — the networkx default for directed graphs. Graphs with
    /// fewer than 3 nodes score 0 everywhere (no intermediate node can
    /// exist), so they are returned as-is.
    pub fn betweenness_centrality_normalized(&self) -> HashMap<Ix, f64> {
        let n = self.all_ids().len();
        let mut bc = self.betweenness_centrality();
        if n > 2 {
            let norm = ((n - 1) * (n - 2)) as f64;
            for v in bc.values_mut() {
                *v /= norm;
            }
        }
        bc
    }

    /// Brandes' single-source accumulation: BFS from `s` counting shortest
    /// paths (`sigma`) and predecessors, then dependency accumulation in
    /// reverse BFS order, added into `bc`.
    fn accumulate_from(&self, s: Ix, bc: &mut HashMap<Ix, f64>) {
        let mut sigma: HashMap<Ix, f64> = HashMap::new();
        let mut dist: HashMap<Ix, i64> = HashMap::new();
        let mut preds: HashMap<Ix, Vec<Ix>> = HashMap::new();
        let mut order: Vec<Ix> = Vec::new();
        let mut queue: VecDeque<Ix> = VecDeque::new();

        sigma.insert(s, 1.0);
        dist.insert(s, 0);
        queue.push_back(s);
        while let Some(v) = queue.pop_front() {
            order.push(v);
            let Some(&dv) = dist.get(&v) else { continue };
            let Some(&sv) = sigma.get(&v) else { continue };
            let Some(node) = self.get(v) else { continue };
            for &w in node.children() {
                match dist.get(&w) {
                    None => {
                        // first discovery of w, at distance dv + 1
                        dist.insert(w, dv + 1);
                        sigma.insert(w, sv);
                        preds.entry(w).or_default().push(v);
                        queue.push_back(w);
                    }
                    Some(&dw) if dw == dv + 1 => {
                        // another shortest path to w through v
                        *sigma.entry(w).or_insert(0.0) += sv;
                        preds.entry(w).or_default().push(v);
                    }
                    _ => {}
                }
            }
        }
        // dependency accumulation in reverse BFS order
        let mut delta: HashMap<Ix, f64> = HashMap::new();
        for &w in order.iter().rev() {
            let dw = delta.get(&w).copied().unwrap_or(0.0);
            if let Some(ps) = preds.get(&w) {
                let Some(&sw) = sigma.get(&w) else { continue };
                for &v in ps {
                    let Some(&sv) = sigma.get(&v) else { continue };
                    *delta.entry(v).or_insert(0.0) += (sv / sw) * (1.0 + dw);
                }
            }
            if w != s {
                // skip dangling ids (incoherent graphs): no panic, best effort
                if let Some(entry) = bc.get_mut(&w) {
                    *entry += dw;
                }
            }
        }
    }
}

#[cfg(test)]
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
    fn path_graph_scores_middle_nodes() {
        // 1→2→3→4 : pairs (1,3) and (1,4) pass through 2 ; (1,4) and (2,4)
        // pass through 3
        let g = graph(&[(1, 2), (2, 3), (3, 4)], 4);
        let bc = g.betweenness_centrality();
        assert_eq!(bc[&1], 0.0);
        assert_eq!(bc[&2], 2.0);
        assert_eq!(bc[&3], 2.0);
        assert_eq!(bc[&4], 0.0);
    }

    #[test]
    fn diamond_splits_score_between_branches() {
        // 1→2, 1→3, 2→4, 3→4 : two shortest 1→4 paths, 1/2 through each
        let g = graph(&[(1, 2), (1, 3), (2, 4), (3, 4)], 4);
        let bc = g.betweenness_centrality();
        assert!((bc[&2] - 0.5).abs() < 1e-12);
        assert!((bc[&3] - 0.5).abs() < 1e-12);
        assert_eq!(bc[&1], 0.0);
        assert_eq!(bc[&4], 0.0);
    }

    #[test]
    fn outward_star_scores_zero() {
        // every reachable pair is a direct edge: no intermediate node
        let g = graph(&[(1, 2), (1, 3), (1, 4)], 4);
        let bc = g.betweenness_centrality();
        assert!(bc.values().all(|&v| v == 0.0));
    }

    #[test]
    fn normalized_scales_by_directed_maximum() {
        let g = graph(&[(1, 2), (2, 3), (3, 4)], 4);
        let bc = g.betweenness_centrality_normalized();
        // directed maximum = (n-1)(n-2) = 6
        assert!((bc[&2] - 2.0 / 6.0).abs() < 1e-12);
        assert!((bc[&3] - 2.0 / 6.0).abs() < 1e-12);
    }

    #[test]
    fn empty_and_singleton_graphs_score_zero() {
        let g: Graph<Dag, Node, (), i64> = Graph::new();
        assert!(g.betweenness_centrality().is_empty());
        let g = graph(&[], 1);
        assert_eq!(g.betweenness_centrality()[&1], 0.0);
        assert_eq!(g.betweenness_centrality_normalized()[&1], 0.0);
    }

    /// Naive reference: enumerate every shortest path between every ordered
    /// pair (DFS on the BFS level graph) and credit each intermediate node
    /// with `1 / (number of shortest paths)`.
    fn naive_betweenness(g: &Graph<Dag, Node, (), i64>) -> HashMap<i64, f64> {
        let ids = g.all_ids();
        let mut bc: HashMap<i64, f64> = ids.iter().map(|&id| (id, 0.0)).collect();
        for &s in &ids {
            // BFS distances from s
            let mut dist: HashMap<i64, usize> = HashMap::new();
            let mut queue = VecDeque::new();
            dist.insert(s, 0);
            queue.push_back(s);
            while let Some(v) = queue.pop_front() {
                let Some(&dv) = dist.get(&v) else { continue };
                let Some(node) = g.get(v) else { continue };
                for &w in node.children() {
                    if let std::collections::hash_map::Entry::Vacant(e) = dist.entry(w) {
                        e.insert(dv + 1);
                        queue.push_back(w);
                    }
                }
            }
            for &t in &ids {
                if s == t {
                    continue;
                }
                let Some(&dt) = dist.get(&t) else { continue };
                if dt < 2 {
                    continue; // no intermediate node possible
                }
                // enumerate shortest s→t paths: each step must increase the
                // BFS distance by exactly 1 and never exceed dist[t]
                let mut path_count = 0u64;
                let mut credit: HashMap<i64, u64> = HashMap::new();
                let mut stack: Vec<(i64, Vec<i64>)> = vec![(s, vec![s])];
                while let Some((v, path)) = stack.pop() {
                    if v == t {
                        path_count += 1;
                        for &u in path.iter().skip(1).take(path.len() - 2) {
                            *credit.entry(u).or_insert(0) += 1;
                        }
                        continue;
                    }
                    let Some(&dv) = dist.get(&v) else { continue };
                    let Some(node) = g.get(v) else { continue };
                    for &w in node.children() {
                        if dist.get(&w) == Some(&(dv + 1)) && dist[&w] <= dt {
                            let mut p = path.clone();
                            p.push(w);
                            stack.push((w, p));
                        }
                    }
                }
                if path_count > 0 {
                    for (&u, &c) in &credit {
                        if let Some(entry) = bc.get_mut(&u) {
                            *entry += c as f64 / path_count as f64;
                        }
                    }
                }
            }
        }
        bc
    }

    #[test]
    fn matches_naive_on_random_dags() {
        for seed in 1..=8u64 {
            let g: Graph<Dag, Node, (), i64> = random_dag(10, 0.2, seed);
            let fast = g.betweenness_centrality();
            let slow = naive_betweenness(&g);
            for (&id, &v) in &fast {
                let expected = slow.get(&id).copied().unwrap_or(0.0);
                assert!(
                    (v - expected).abs() < 1e-9,
                    "seed {seed} node {id}: brandes {v} != naive {expected}"
                );
            }
        }
    }
}
