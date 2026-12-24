//! Compatibility layer with the [`petgraph`](https://docs.rs/petgraph) ecosystem
//! (feature `petgraph-compat`).
//!
//! `&Graph<C, N, E>` implements petgraph's `visit` traits (`GraphBase`, `Data`,
//! `GraphProp`, `Visitable`, `IntoNeighbors`, `IntoNeighborsDirected`,
//! `IntoNodeIdentifiers`, `IntoEdgeReferences`), so the petgraph algorithms
//! whose trait bounds these satisfy — toposort, SCC, reachability,
//! dominators, bridges, greedy matching, DOT export, … — run directly on a
//! constrained multitree, while the `Constraints` type still guarantees the
//! structural invariants at construction time.
//!
//! Algorithms requiring `IntoEdges`/`IntoEdgesDirected`, `NodeCount`,
//! `NodeCompactIndexable` or `GetAdjacencyMatrix` (weighted shortest paths,
//! max flow, `page_rank`, `maximal_cliques`…) do **not** compile on `&Graph`
//! yet; algorithms bounded on `NodeId: GraphIndex` (VF2 isomorphism,
//! `greedy_feedback_arc_set`) are blocked by design (petgraph's `GraphIndex`
//! only exists for its own index types). See `docs/petgraph-compat.md` for
//! the verified surface (compile + run checked against petgraph 0.8.3 on
//! 2026-12-22).
//!
//! ```rust
//! use mirt_core::model::{Graph, Node};
//! use petgraph::algo::has_path_connecting;
//!
//! let mut g: Graph = Graph::new();
//! g.add_node(Node::new(1, "a"));
//! g.add_node(Node::new(2, "b"));
//! g.link(1, 2).unwrap();
//! assert!(has_path_connecting(&g, 1, 2, None));
//! ```

use std::collections::HashSet;

use petgraph::Directed;
use petgraph::visit::{
    Data, EdgeRef, GraphBase, GraphProp, IntoEdgeReferences, IntoNeighbors, IntoNeighborsDirected,
    IntoNodeIdentifiers, IntoNodeReferences, NodeIndexable, NodeRef, Visitable,
};

use crate::constraints::Constraints;
use crate::index::IndexType;
use crate::model::{Graph, NodeData};

/// An edge reference borrowed from the graph: `(origin, dest)` with its
/// (copied) weight. `E: Copy` because petgraph's `EdgeRef` must be `Copy`.
#[derive(Debug, Clone, Copy)]
pub struct MirtEdgeRef<E: Copy, Ix: IndexType = i64> {
    /// Edge id = `(origin, dest)`.
    pub id: (Ix, Ix),
    /// Source node.
    pub source: Ix,
    /// Target node.
    pub target: Ix,
    /// Edge weight.
    pub weight: E,
}

impl<E: Copy, Ix: IndexType> EdgeRef for MirtEdgeRef<E, Ix> {
    type NodeId = Ix;
    type EdgeId = (Ix, Ix);
    type Weight = E;
    fn source(&self) -> Ix {
        self.source
    }
    fn target(&self) -> Ix {
        self.target
    }
    fn weight(&self) -> &E {
        &self.weight
    }
    fn id(&self) -> (Ix, Ix) {
        self.id
    }
}

// `GraphBase`/`Data`/`GraphProp`/`Visitable`/`NodeIndexable` are implemented on
// the owned `Graph` (petgraph's convention); `&Graph` then gets `GraphRef` and
// the `Into*` traits below.
impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> GraphBase for Graph<C, N, E, Ix> {
    type NodeId = Ix;
    type EdgeId = (Ix, Ix);
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Data for Graph<C, N, E, Ix> {
    type NodeWeight = N;
    type EdgeWeight = E;
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> GraphProp for Graph<C, N, E, Ix> {
    type EdgeType = Directed;
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Visitable for Graph<C, N, E, Ix> {
    type Map = HashSet<Ix>;
    fn visit_map(&self) -> HashSet<Ix> {
        HashSet::new()
    }
    fn reset_map(&self, map: &mut HashSet<Ix>) {
        map.clear();
    }
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> NodeIndexable for Graph<C, N, E, Ix> {
    /// Upper bound on node indices: `max_id + 1`, not the node count, so the
    /// petgraph contract `to_index(a) < node_bound()` holds with stable ids
    /// and the holes left by `remove_node`.
    fn node_bound(&self) -> usize {
        self.nodes()
            .keys()
            .map(|k| k.to_usize())
            .max()
            .map_or(0, |m| m.saturating_add(1))
    }
    fn to_index(&self, id: Ix) -> usize {
        id.to_usize()
    }
    fn from_index(&self, ix: usize) -> Ix {
        Ix::from_usize(ix)
    }
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> IntoNeighbors for &Graph<C, N, E, Ix> {
    type Neighbors = std::vec::IntoIter<Ix>;
    fn neighbors(self, a: Ix) -> std::vec::IntoIter<Ix> {
        self.get(a)
            .map(|n| n.children().to_vec())
            .unwrap_or_default()
            .into_iter()
    }
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> IntoNeighborsDirected
    for &Graph<C, N, E, Ix>
{
    type NeighborsDirected = std::vec::IntoIter<Ix>;
    fn neighbors_directed(self, a: Ix, dir: petgraph::Direction) -> std::vec::IntoIter<Ix> {
        let n = self.get(a);
        match dir {
            petgraph::Direction::Outgoing => n
                .map(|x| x.children().to_vec())
                .unwrap_or_default()
                .into_iter(),
            petgraph::Direction::Incoming => n
                .map(|x| x.parents().to_vec())
                .unwrap_or_default()
                .into_iter(),
        }
    }
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> IntoNodeIdentifiers
    for &Graph<C, N, E, Ix>
{
    type NodeIdentifiers = std::vec::IntoIter<Ix>;
    fn node_identifiers(self) -> Self::NodeIdentifiers {
        self.nodes().keys().copied().collect::<Vec<_>>().into_iter()
    }
}

/// A node reference borrowed from the graph: `(id, &payload)`.
#[derive(Debug)]
pub struct MirtNodeRef<'a, N, Ix: IndexType = i64> {
    /// Node id.
    pub id: Ix,
    /// Node payload.
    pub weight: &'a N,
}

// Manual impls: `&N` is always Copy, a derive would add a spurious `N: Copy` bound.
impl<N, Ix: IndexType> Clone for MirtNodeRef<'_, N, Ix> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<N, Ix: IndexType> Copy for MirtNodeRef<'_, N, Ix> {}

impl<N, Ix: IndexType> NodeRef for MirtNodeRef<'_, N, Ix> {
    type NodeId = Ix;
    type Weight = N;
    fn id(&self) -> Ix {
        self.id
    }
    fn weight(&self) -> &N {
        self.weight
    }
}

impl<'a, C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> IntoNodeReferences
    for &'a Graph<C, N, E, Ix>
{
    type NodeRef = MirtNodeRef<'a, N, Ix>;
    type NodeReferences = Box<dyn Iterator<Item = MirtNodeRef<'a, N, Ix>> + 'a>;
    fn node_references(self) -> Self::NodeReferences {
        Box::new(
            self.nodes()
                .iter()
                .map(|(&id, n)| MirtNodeRef { id, weight: n }),
        )
    }
}

impl<'a, C: Constraints, N: NodeData<Ix>, E: Copy, Ix: IndexType> IntoEdgeReferences
    for &'a Graph<C, N, E, Ix>
{
    type EdgeRef = MirtEdgeRef<E, Ix>;
    type EdgeReferences = Box<dyn Iterator<Item = MirtEdgeRef<E, Ix>> + 'a>;
    fn edge_references(self) -> Self::EdgeReferences {
        Box::new(self.weights().iter().map(|(&(u, v), w)| MirtEdgeRef {
            id: (u, v),
            source: u,
            target: v,
            weight: *w,
        }))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    #[cfg(not(feature = "unchecked"))]
    use super::*;
    #[cfg(not(feature = "unchecked"))]
    use crate::model::Node;

    #[test]
    #[cfg(not(feature = "unchecked"))]
    fn petgraph_algos_run_on_multitree() {
        let mut g: Graph = Graph::new();
        for id in 1..=5 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        g.link(2, 4).unwrap();
        g.link(3, 4).unwrap_err(); // diamond rejected in strict multitree
        g.link(3, 5).unwrap();

        // toposort (petgraph) respects parent-before-child
        let order = petgraph::algo::toposort(&g, None).unwrap();
        let pos: std::collections::HashMap<i64, usize> =
            order.iter().enumerate().map(|(i, &n)| (n, i)).collect();
        assert!(pos[&1] < pos[&2] && pos[&2] < pos[&4] && pos[&3] < pos[&5]);

        // connectivity (petgraph)
        assert!(petgraph::algo::has_path_connecting(&g, 1, 4, None));
        assert!(!petgraph::algo::has_path_connecting(&g, 4, 1, None));

        // strongly connected components (petgraph): a multitree is fully acyclic
        let sccs = petgraph::algo::kosaraju_scc(&g);
        assert_eq!(sccs.len(), 5);
    }

    /// Regression (code-scanning alert #8): `node_bound` must exceed every
    /// `to_index`, even with stable ids and the holes left by `remove_node`
    /// (petgraph allocates node-indexed arrays of size `node_bound`).
    /// Not gated on `unchecked`: this test does not rely on link validation,
    /// and the module only exists under the `petgraph-compat` feature — gating
    /// it on `not(unchecked)` would make it run in no CI configuration.
    #[test]
    fn node_bound_covers_stable_ids_and_holes() {
        use super::*;
        use crate::model::Node;

        let mut g: Graph = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();
        g.remove_node(2).unwrap(); // hole: remaining ids {1, 3}

        assert_eq!(g.node_bound(), 4); // max id 3 + 1, not the node count (2)
        assert!(g.to_index(1) < g.node_bound());
        assert!(g.to_index(3) < g.node_bound());

        // A petgraph algo allocating by node_bound must not panic.
        let sccs = petgraph::algo::tarjan_scc(&g);
        assert_eq!(sccs.len(), 2);
    }
}
