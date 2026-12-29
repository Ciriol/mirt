//! Shared undirected-projection helper (internal).
//!
//! Several measures (modularity, k-core, clustering) are defined on the
//! **undirected projection** of the graph — edge direction ignored. In a DAG
//! the projection is a simple graph: reciprocal edges would form a 2-cycle,
//! which constraints forbid, so each directed edge contributes exactly one
//! undirected edge. This module builds that projection once so every
//! consumer shares the same semantics (and the same best-effort behavior:
//! dangling children are skipped, no panic).

use std::collections::{HashMap, HashSet};

use crate::constraints::Constraints;
use crate::index::IndexType;
use crate::model::{Graph, NodeData};

/// Undirected projection of a graph: adjacency sets ignoring edge direction.
pub(crate) struct UndirectedProjection<Ix: IndexType> {
    adj: HashMap<Ix, HashSet<Ix>>,
}

impl<Ix: IndexType> UndirectedProjection<Ix> {
    /// Build the projection of `g`. Each directed edge `v→w` (with both
    /// endpoints present) becomes the undirected edge `{v, w}`.
    pub(crate) fn of<C: Constraints, N: NodeData<Ix>, E>(g: &Graph<C, N, E, Ix>) -> Self {
        let ids = g.all_ids();
        let id_set: HashSet<Ix> = ids.iter().copied().collect();
        let mut adj: HashMap<Ix, HashSet<Ix>> =
            ids.iter().map(|&id| (id, HashSet::new())).collect();
        for &v in &ids {
            if g.get(v).is_none() {
                continue;
            };
            for &w in g.children(v) {
                if !id_set.contains(&w) {
                    continue; // dangling child: best effort, no panic
                }
                if let Some(set) = adj.get_mut(&v) {
                    set.insert(w);
                }
                if let Some(set) = adj.get_mut(&w) {
                    set.insert(v);
                }
            }
        }
        Self { adj }
    }

    /// Node ids of the projection.
    pub(crate) fn nodes(&self) -> impl Iterator<Item = &Ix> {
        self.adj.keys()
    }

    /// Neighbor set of `v` (`None` if `v` is absent).
    pub(crate) fn neighbors(&self, v: &Ix) -> Option<&HashSet<Ix>> {
        self.adj.get(v)
    }

    /// Undirected degree of `v` (0 if absent).
    pub(crate) fn degree(&self, v: &Ix) -> usize {
        self.adj.get(v).map_or(0, |s| s.len())
    }

    /// Number of undirected edges (`sum(degrees) / 2`).
    pub(crate) fn edge_count(&self) -> usize {
        self.adj.values().map(|s| s.len()).sum::<usize>() / 2
    }

    /// Number of common neighbors of `a` and `b` (0 if either is absent).
    pub(crate) fn common_neighbors(&self, a: &Ix, b: &Ix) -> usize {
        match (self.adj.get(a), self.adj.get(b)) {
            (Some(sa), Some(sb)) => sa.intersection(sb).count(),
            _ => 0,
        }
    }
}
