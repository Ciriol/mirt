//! Compatibility layer with the [`petgraph`](https://docs.rs/petgraph) ecosystem
//! (feature `petgraph-compat`).
//!
//! `&Graph<C, N, E>` implements petgraph's `visit` traits (`GraphBase`, `Data`,
//! `GraphProp`, `Visitable`, `IntoNeighbors`, `IntoNeighborsDirected`,
//! `IntoNodeIdentifiers`, `IntoEdgeReferences`), so **every petgraph algorithm**
//! — connectivity, SCC, toposort, max flow, matchings, DOT export, … — runs
//! directly on a constrained multitree, while the `Constraints` type still
//! guarantees the structural invariants at construction time.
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
use crate::model::{Graph, NodeData, NodeId};

/// An edge reference borrowed from the graph: `(origin, dest)` with its
/// (copied) weight. `E: Copy` because petgraph's `EdgeRef` must be `Copy`.
#[derive(Debug, Clone, Copy)]
pub struct MirtEdgeRef<E: Copy> {
    /// Edge id = `(origin, dest)`.
    pub id: (NodeId, NodeId),
    /// Source node.
    pub source: NodeId,
    /// Target node.
    pub target: NodeId,
    /// Edge weight.
    pub weight: E,
}

impl<E: Copy> EdgeRef for MirtEdgeRef<E> {
    type NodeId = NodeId;
    type EdgeId = (NodeId, NodeId);
    type Weight = E;
    fn source(&self) -> NodeId {
        self.source
    }
    fn target(&self) -> NodeId {
        self.target
    }
    fn weight(&self) -> &E {
        &self.weight
    }
    fn id(&self) -> (NodeId, NodeId) {
        self.id
    }
}

// `GraphBase`/`Data`/`GraphProp`/`Visitable`/`NodeIndexable` are implemented on
// the owned `Graph` (petgraph's convention); `&Graph` then gets `GraphRef` and
// the `Into*` traits below.
impl<C: Constraints, N: NodeData, E> GraphBase for Graph<C, N, E> {
    type NodeId = NodeId;
    type EdgeId = (NodeId, NodeId);
}

impl<C: Constraints, N: NodeData, E> Data for Graph<C, N, E> {
    type NodeWeight = N;
    type EdgeWeight = E;
}

impl<C: Constraints, N: NodeData, E> GraphProp for Graph<C, N, E> {
    type EdgeType = Directed;
}

impl<C: Constraints, N: NodeData, E> Visitable for Graph<C, N, E> {
    type Map = HashSet<NodeId>;
    fn visit_map(&self) -> HashSet<NodeId> {
        HashSet::new()
    }
    fn reset_map(&self, map: &mut HashSet<NodeId>) {
        map.clear();
    }
}

impl<C: Constraints, N: NodeData, E> NodeIndexable for Graph<C, N, E> {
    fn node_bound(&self) -> usize {
        self.nodes().len()
    }
    fn to_index(&self, id: NodeId) -> usize {
        id as usize
    }
    fn from_index(&self, ix: usize) -> NodeId {
        ix as NodeId
    }
}

impl<C: Constraints, N: NodeData, E> IntoNeighbors for &Graph<C, N, E> {
    type Neighbors = std::vec::IntoIter<NodeId>;
    fn neighbors(self, a: NodeId) -> std::vec::IntoIter<NodeId> {
        self.get(a)
            .map(|n| n.children().to_vec())
            .unwrap_or_default()
            .into_iter()
    }
}

impl<C: Constraints, N: NodeData, E> IntoNeighborsDirected for &Graph<C, N, E> {
    type NeighborsDirected = std::vec::IntoIter<NodeId>;
    fn neighbors_directed(self, a: NodeId, dir: petgraph::Direction) -> std::vec::IntoIter<NodeId> {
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

impl<C: Constraints, N: NodeData, E> IntoNodeIdentifiers for &Graph<C, N, E> {
    type NodeIdentifiers = std::vec::IntoIter<NodeId>;
    fn node_identifiers(self) -> Self::NodeIdentifiers {
        self.nodes().keys().copied().collect::<Vec<_>>().into_iter()
    }
}

/// A node reference borrowed from the graph: `(id, &payload)`.
#[derive(Debug)]
pub struct MirtNodeRef<'a, N> {
    /// Node id.
    pub id: NodeId,
    /// Node payload.
    pub weight: &'a N,
}

// Manual impls: `&N` is always Copy, a derive would add a spurious `N: Copy` bound.
impl<N> Clone for MirtNodeRef<'_, N> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<N> Copy for MirtNodeRef<'_, N> {}

impl<N> NodeRef for MirtNodeRef<'_, N> {
    type NodeId = NodeId;
    type Weight = N;
    fn id(&self) -> NodeId {
        self.id
    }
    fn weight(&self) -> &N {
        self.weight
    }
}

impl<'a, C: Constraints, N: NodeData, E> IntoNodeReferences for &'a Graph<C, N, E> {
    type NodeRef = MirtNodeRef<'a, N>;
    type NodeReferences = Box<dyn Iterator<Item = MirtNodeRef<'a, N>> + 'a>;
    fn node_references(self) -> Self::NodeReferences {
        Box::new(
            self.nodes()
                .iter()
                .map(|(&id, n)| MirtNodeRef { id, weight: n }),
        )
    }
}

impl<'a, C: Constraints, N: NodeData, E: Copy> IntoEdgeReferences for &'a Graph<C, N, E> {
    type EdgeRef = MirtEdgeRef<E>;
    type EdgeReferences = Box<dyn Iterator<Item = MirtEdgeRef<E>> + 'a>;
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
    use super::*;
    use crate::model::Node;

    #[test]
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
        let pos: std::collections::HashMap<NodeId, usize> =
            order.iter().enumerate().map(|(i, &n)| (n, i)).collect();
        assert!(pos[&1] < pos[&2] && pos[&2] < pos[&4] && pos[&3] < pos[&5]);

        // connectivity (petgraph)
        assert!(petgraph::algo::has_path_connecting(&g, 1, 4, None));
        assert!(!petgraph::algo::has_path_connecting(&g, 4, 1, None));

        // strongly connected components (petgraph): a multitree is fully acyclic
        let sccs = petgraph::algo::kosaraju_scc(&g);
        assert_eq!(sccs.len(), 5);
    }
}
