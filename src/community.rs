//! Community utilities: modularity score on the undirected projection.
//!
//! The modularity of a partition (Newman & Girvan 2004) measures how much
//! more edge density falls inside communities than expected by chance —
//! the objective that community-detection algorithms (Louvain, label
//! propagation, …) maximize. This module currently provides the **score**:
//! [`Graph::modularity`] evaluates a user-supplied partition, which is
//! useful on its own (compare partitions, validate a detection run) and is
//! the building block for the planned Louvain implementation.
//!
//! Semantics: the score is computed on the **undirected projection** of the
//! graph (edge direction ignored), matching networkx `modularity` for
//! undirected graphs and the planned Louvain semantics. In a DAG the
//! projection is a simple graph — reciprocal edges would form a cycle — so
//! each directed edge contributes exactly one undirected edge.
//!
//! Refs: Newman & Girvan, "Finding and evaluating community structure in
//! networks", *Phys. Rev. E* 69, 2004; networkx `modularity`.

use std::collections::{HashMap, HashSet};

use crate::constraints::Constraints;
use crate::index::IndexType;
use crate::model::{Graph, NodeData};

/// Error returned by [`Graph::modularity`] when the partition does not
/// match the graph's node set exactly.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ModularityError<Ix: IndexType = i64> {
    /// Graph nodes missing from the partition.
    #[error("partition is missing graph nodes: {0:?}")]
    MissingNodes(Vec<Ix>),
    /// Partition entries referencing nodes absent from the graph.
    #[error("partition references unknown nodes: {0:?}")]
    UnknownNodes(Vec<Ix>),
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Modularity Q of `partition` on the undirected projection of the graph.
    ///
    /// `partition` maps every node id to a community id (any `usize`
    /// labels). Returns [`ModularityError::MissingNodes`] /
    /// [`ModularityError::UnknownNodes`] if it does not cover the graph's
    /// node set exactly.
    ///
    /// Formula (community form): `Q = Σ_c [ l_c/m − (d_c/2m)² ]`, where for
    /// each community `c`, `l_c` is its internal edge count, `d_c` the sum
    /// of its nodes' undirected degrees, and `m` the total undirected edge
    /// count. Properties: `Q(all-in-one) = 0`, `Q(singletons) ≤ 0`, and
    /// good community structure scores towards 1. Returns `Ok(0.0)` for
    /// edgeless graphs (modularity is undefined there; all partitions are
    /// equivalent).
    ///
    /// Complexity: O(V + E). Best-effort on incoherent graphs (dangling
    /// children are skipped, no panic).
    pub fn modularity(&self, partition: &HashMap<Ix, usize>) -> Result<f64, ModularityError<Ix>> {
        let ids = self.all_ids();
        let id_set: HashSet<Ix> = ids.iter().copied().collect();
        let missing: Vec<Ix> = ids
            .iter()
            .copied()
            .filter(|id| !partition.contains_key(id))
            .collect();
        if !missing.is_empty() {
            return Err(ModularityError::MissingNodes(missing));
        }
        let unknown: Vec<Ix> = partition
            .keys()
            .copied()
            .filter(|id| !id_set.contains(id))
            .collect();
        if !unknown.is_empty() {
            return Err(ModularityError::UnknownNodes(unknown));
        }

        // One pass over the directed edges gives the whole undirected
        // projection (each edge is seen once, from its origin).
        let mut deg: HashMap<Ix, u64> = ids.iter().map(|&id| (id, 0)).collect();
        let mut internal: HashMap<usize, u64> = HashMap::new(); // l_c
        let mut m: u64 = 0;
        for &v in &ids {
            let Some(node) = self.get(v) else { continue };
            for &w in node.children() {
                if !id_set.contains(&w) {
                    continue; // dangling child: best effort, no panic
                }
                m += 1;
                if let Some(e) = deg.get_mut(&v) {
                    *e += 1;
                }
                if let Some(e) = deg.get_mut(&w) {
                    *e += 1;
                }
                let cv = partition[&v];
                let cw = partition[&w];
                if cv == cw {
                    *internal.entry(cv).or_insert(0) += 1;
                }
            }
        }
        if m == 0 {
            return Ok(0.0);
        }

        // d_c: sum of undirected degrees per community
        let mut d: HashMap<usize, u64> = HashMap::new();
        for &id in &ids {
            *d.entry(partition[&id]).or_insert(0) += deg[&id];
        }

        let m_f = m as f64;
        let mut q = 0.0;
        for (&c, &dc) in &d {
            let lc = internal.get(&c).copied().unwrap_or(0) as f64;
            let dc_f = dc as f64;
            q += lc / m_f - (dc_f / (2.0 * m_f)).powi(2);
        }
        Ok(q)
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

    /// Two undirected triangles joined by a bridge, as a valid DAG (all
    /// edges point forward): 1→2, 1→3, 2→3 | 3→4 | 4→5, 4→6, 5→6.
    fn two_triangles() -> Graph<Dag, Node, (), i64> {
        graph(&[(1, 2), (1, 3), (2, 3), (3, 4), (4, 5), (4, 6), (5, 6)], 6)
    }

    fn partition_of(pairs: &[(i64, usize)]) -> HashMap<i64, usize> {
        pairs.iter().copied().collect()
    }

    #[test]
    fn two_triangles_bridge_scores_five_fourteenths() {
        let g = two_triangles();
        // communities {1,2,3} and {4,5,6}: m=7, l_c=3 each, d_c=7 each
        // Q = 2 × (3/7 − (7/14)²) = 5/14
        let p = partition_of(&[(1, 0), (2, 0), (3, 0), (4, 1), (5, 1), (6, 1)]);
        let q = g.modularity(&p).expect("valid partition");
        assert!((q - 5.0 / 14.0).abs() < 1e-12, "Q = {q}");
    }

    #[test]
    fn all_in_one_scores_zero() {
        let g = two_triangles();
        let p = partition_of(&[(1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 0)]);
        assert_eq!(g.modularity(&p).expect("valid partition"), 0.0);
    }

    #[test]
    fn singletons_score_negative() {
        let g = two_triangles();
        let p = partition_of(&[(1, 0), (2, 1), (3, 2), (4, 3), (5, 4), (6, 5)]);
        // Q = −Σ (d_i/2m)² = −(4×(2/14)² + 2×(3/14)²) = −17/98
        let q = g.modularity(&p).expect("valid partition");
        assert!((q - (-17.0 / 98.0)).abs() < 1e-12, "Q = {q}");
        assert!(q < 0.0);
    }

    #[test]
    fn path_graph_split_scores_one_sixth() {
        // 1→2→3→4, partition {1,2} | {3,4}: m=3, l_c=1 each, d_c=3 each
        // Q = 2 × (1/3 − (3/6)²) = 1/6
        let g = graph(&[(1, 2), (2, 3), (3, 4)], 4);
        let p = partition_of(&[(1, 0), (2, 0), (3, 1), (4, 1)]);
        let q = g.modularity(&p).expect("valid partition");
        assert!((q - 1.0 / 6.0).abs() < 1e-12, "Q = {q}");
    }

    #[test]
    fn partition_must_cover_the_node_set_exactly() {
        let g = two_triangles();
        let missing = partition_of(&[(1, 0), (2, 0), (3, 0), (4, 1), (5, 1)]);
        assert!(matches!(
            g.modularity(&missing),
            Err(ModularityError::MissingNodes(v)) if v == vec![6]
        ));
        let mut unknown = partition_of(&[(1, 0), (2, 0), (3, 0), (4, 1), (5, 1), (6, 1)]);
        unknown.insert(99, 2);
        assert!(matches!(
            g.modularity(&unknown),
            Err(ModularityError::UnknownNodes(v)) if v == vec![99]
        ));
    }

    #[test]
    fn edgeless_graph_scores_zero() {
        let g = graph(&[], 3);
        let p = partition_of(&[(1, 0), (2, 1), (3, 2)]);
        assert_eq!(g.modularity(&p).expect("valid partition"), 0.0);
    }

    /// Naive reference: the double-sum definition
    /// Q = (1/2m) Σ_{i,j} [ A_ij − k_i·k_j/(2m) ] · δ(c_i, c_j),
    /// including the i == j terms, on the undirected projection.
    fn naive_modularity(g: &Graph<Dag, Node, (), i64>, partition: &HashMap<i64, usize>) -> f64 {
        let ids = g.all_ids();
        let mut adj: HashSet<(i64, i64)> = HashSet::new();
        let mut deg: HashMap<i64, u64> = ids.iter().map(|&id| (id, 0)).collect();
        for &v in &ids {
            let Some(node) = g.get(v) else { continue };
            for &w in node.children() {
                if !ids.contains(&w) {
                    continue;
                }
                let key = if v < w { (v, w) } else { (w, v) };
                if adj.insert(key) {
                    *deg.get_mut(&v).expect("v in ids") += 1;
                    *deg.get_mut(&w).expect("w in ids") += 1;
                }
            }
        }
        let m = adj.len() as f64;
        if m == 0.0 {
            return 0.0;
        }
        let mut sum = 0.0;
        for &i in &ids {
            for &j in &ids {
                if partition[&i] != partition[&j] {
                    continue;
                }
                let a = if i != j && adj.contains(&(if i < j { (i, j) } else { (j, i) })) {
                    1.0
                } else {
                    0.0
                };
                let ki = deg[&i] as f64;
                let kj = deg[&j] as f64;
                sum += a - ki * kj / (2.0 * m);
            }
        }
        sum / (2.0 * m)
    }

    #[test]
    fn matches_naive_on_random_dags_and_partitions() {
        for seed in 1..=8u64 {
            let g: Graph<Dag, Node, (), i64> = random_dag(10, 0.2, seed);
            // deterministic pseudo-random partition: 3 communities spread
            // by a hash of the node id
            let p: HashMap<i64, usize> = g
                .all_ids()
                .iter()
                .map(|&id| {
                    let h = (id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                    (id, (h >> 32) as usize % 3)
                })
                .collect();
            let fast = g.modularity(&p).expect("valid partition");
            let slow = naive_modularity(&g, &p);
            assert!(
                (fast - slow).abs() < 1e-9,
                "seed {seed}: community-form {fast} != naive {slow}"
            );
            // invariant: the all-in-one partition always scores exactly 0
            let all: HashMap<i64, usize> = g.all_ids().iter().map(|&id| (id, 0)).collect();
            assert_eq!(g.modularity(&all).expect("valid partition"), 0.0);
        }
    }
}
