//! Compatibility layer with the [`petgraph`](https://docs.rs/petgraph) ecosystem
//! (feature `petgraph-compat`).
//!
//! `&Graph<C, N, E>` implements petgraph's `visit` traits (`GraphBase`, `Data`,
//! `GraphProp`, `Visitable`, `NodeIndexable`, `NodeCount`, `IntoNeighbors`,
//! `IntoNeighborsDirected`, `IntoNodeIdentifiers`, `IntoNodeReferences`,
//! `IntoEdgeReferences`, `IntoEdges`, `IntoEdgesDirected`), so the petgraph
//! algorithms whose trait bounds these satisfy — toposort, SCC, reachability,
//! dominators, DOT export, and shortest paths (`dijkstra`, `astar`,
//! `bellman_ford`, `spfa`, `johnson` all-pairs, …) — run directly on a
//! constrained multitree, while the `Constraints` type still guarantees the
//! structural invariants at construction time.
//!
//! **Scope limit**: `IntoNeighbors` yields **outgoing** neighbors only, so
//! algorithms with *undirected* semantics (`bridges`, matchings, coloring,
//! `is_bipartite_undirected`, `min_spanning_tree`, `articulation_points`, …)
//! compile and run but do **not** see a true undirected projection — they are
//! not covered by the « verified working » claim in `docs/petgraph-compat.md`
//! until a dedicated fail-closed undirected view lands.
//!
//! ## Iterator order contract (determinism)
//!
//! Every iterator this module exposes yields items in a **canonical sorted
//! order**, independent of the internal `HashMap` iteration order (which is
//! randomized per process):
//!
//! - [`IntoNodeIdentifiers::node_identifiers`] and
//!   [`IntoNodeReferences::node_references`]: ascending node id;
//! - [`IntoEdgeReferences::edge_references`]: lexicographic `(source, target)`;
//! - [`IntoNeighbors::neighbors`] and `neighbors_directed(_, Outgoing)`:
//!   ascending child id; `neighbors_directed(_, Incoming)`: ascending parent id;
//! - [`IntoEdges::edges`] and `edges_directed(_, Outgoing)`: ascending target;
//!   `edges_directed(_, Incoming)`: ascending source.
//!
//! This makes petgraph algorithms that enumerate nodes or neighbors (e.g.
//! `greedy_matching`) deterministic across processes. The contract covers
//! **mirt's iterators only**: petgraph's own internal `HashMap`s are not
//! sorted, so an algorithm's output is guaranteed deterministic only when its
//! result does not depend on iterating such internal maps. When petgraph's
//! `UndirectedAdaptor` combines both directions, it chains `Incoming` then
//! `Outgoing` neighbors/edges — each half follows the order above.
//!
//! Caveats (verified by compile + run against petgraph 0.8.3 on 2026-12-22,
//! see `tests/petgraph_compat.rs` and `docs/petgraph-compat.md`):
//! - `page_rank`, `k_shortest_path`, `articulation_points` allocate by
//!   `node_count()` and index by `to_index()`: they require **compact ids**
//!   (0..n, e.g. after [`Graph::compact_ids`]) and may panic otherwise —
//!   the same sharp edge as petgraph's own `StableGraph`.
//! - `NodeCompactIndexable` is deliberately **not** implemented (mirt ids
//!   are stable with holes, like `StableGraph` which petgraph also excludes):
//!   `connected_components` and `floyd_warshall` stay unavailable — use
//!   `johnson` for all-pairs shortest paths.
//! - Algorithms bounded on `NodeId: GraphIndex` (VF2 isomorphism,
//!   `greedy_feedback_arc_set`) are blocked by design (petgraph's
//!   `GraphIndex` only exists for its own index types); `maximal_cliques`
//!   needs `GetAdjacencyMatrix`; max flow (`ford_fulkerson`, `dinics`)
//!   needs `EdgeCount`/`EdgeIndexable`/`DataMap`.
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
use petgraph::Direction;
use petgraph::visit::{
    Data, EdgeRef, GraphBase, GraphProp, IntoEdgeReferences, IntoEdges, IntoEdgesDirected,
    IntoNeighbors, IntoNeighborsDirected, IntoNodeIdentifiers, IntoNodeReferences, NodeCount,
    NodeIndexable, NodeRef, Visitable,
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
    /// Outgoing neighbors (children) of `a`, in **ascending id order**
    /// (canonical order contract, see module docs). Unknown nodes yield an
    /// empty iterator.
    fn neighbors(self, a: Ix) -> std::vec::IntoIter<Ix> {
        let mut children = self
            .get(a)
            .map(|n| n.children().to_vec())
            .unwrap_or_default();
        children.sort_unstable();
        children.into_iter()
    }
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> IntoNeighborsDirected
    for &Graph<C, N, E, Ix>
{
    type NeighborsDirected = std::vec::IntoIter<Ix>;
    /// Neighbors of `a` in the given direction, in **ascending id order**
    /// (children for `Outgoing`, parents for `Incoming`; canonical order
    /// contract, see module docs).
    fn neighbors_directed(self, a: Ix, dir: petgraph::Direction) -> std::vec::IntoIter<Ix> {
        let n = self.get(a);
        let mut ids = match dir {
            petgraph::Direction::Outgoing => n.map(|x| x.children().to_vec()),
            petgraph::Direction::Incoming => n.map(|x| x.parents().to_vec()),
        }
        .unwrap_or_default();
        ids.sort_unstable();
        ids.into_iter()
    }
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> IntoNodeIdentifiers
    for &Graph<C, N, E, Ix>
{
    type NodeIdentifiers = std::vec::IntoIter<Ix>;
    /// All node ids in **ascending order** (canonical order contract, see
    /// module docs) — not the raw `HashMap` key order.
    fn node_identifiers(self) -> Self::NodeIdentifiers {
        let mut ids: Vec<Ix> = self.nodes().keys().copied().collect();
        ids.sort_unstable();
        ids.into_iter()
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
    /// Node references in **ascending id order** (canonical order contract,
    /// see module docs).
    fn node_references(self) -> Self::NodeReferences {
        let mut refs: Vec<MirtNodeRef<'a, N, Ix>> = self
            .nodes()
            .iter()
            .map(|(&id, n)| MirtNodeRef { id, weight: n })
            .collect();
        refs.sort_unstable_by_key(|r| r.id);
        Box::new(refs.into_iter())
    }
}

impl<'a, C: Constraints, N: NodeData<Ix>, E: Copy, Ix: IndexType> IntoEdgeReferences
    for &'a Graph<C, N, E, Ix>
{
    type EdgeRef = MirtEdgeRef<E, Ix>;
    type EdgeReferences = Box<dyn Iterator<Item = MirtEdgeRef<E, Ix>> + 'a>;
    /// Edge references in **lexicographic `(source, target)` order**
    /// (canonical order contract, see module docs).
    fn edge_references(self) -> Self::EdgeReferences {
        let mut refs: Vec<MirtEdgeRef<E, Ix>> = self
            .weights()
            .iter()
            .map(|(&(u, v), w)| MirtEdgeRef {
                id: (u, v),
                source: u,
                target: v,
                weight: *w,
            })
            .collect();
        refs.sort_unstable_by_key(|r| (r.source, r.target));
        Box::new(refs.into_iter())
    }
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> NodeCount for Graph<C, N, E, Ix> {
    /// Number of nodes currently in the graph. Holes left by `remove_node`
    /// are not counted (stable ids are kept); petgraph's blanket impl
    /// delegates `&Graph` to this.
    fn node_count(&self) -> usize {
        self.nodes().len()
    }
}

impl<C: Constraints, N: NodeData<Ix>, E: Copy, Ix: IndexType> IntoEdges for &Graph<C, N, E, Ix> {
    type Edges = std::vec::IntoIter<MirtEdgeRef<E, Ix>>;
    /// Outgoing edges of `a`, in **ascending target order** (canonical order
    /// contract, see module docs). Best-effort, mirroring [`IntoNeighbors`]:
    /// unknown nodes yield an empty iterator and children without a weight
    /// entry (incoherent graphs) are skipped — no panic.
    fn edges(self, a: Ix) -> Self::Edges {
        let mut edges = self
            .get(a)
            .map(|n| {
                n.children()
                    .iter()
                    .filter_map(|&c| {
                        self.weights().get(&(a, c)).map(|w| MirtEdgeRef {
                            id: (a, c),
                            source: a,
                            target: c,
                            weight: *w,
                        })
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        edges.sort_unstable_by_key(|e| e.target);
        edges.into_iter()
    }
}

impl<C: Constraints, N: NodeData<Ix>, E: Copy, Ix: IndexType> IntoEdgesDirected
    for &Graph<C, N, E, Ix>
{
    type EdgesDirected = std::vec::IntoIter<MirtEdgeRef<E, Ix>>;
    /// Edges of `a` in the given direction: outgoing (children, ascending
    /// target) or incoming (parents, ascending source). Canonical order
    /// contract, see module docs. Same best-effort semantics as
    /// [`IntoEdges::edges`].
    fn edges_directed(self, a: Ix, dir: Direction) -> Self::EdgesDirected {
        match dir {
            Direction::Outgoing => self.edges(a),
            Direction::Incoming => {
                let mut edges = self
                    .get(a)
                    .map(|n| {
                        n.parents()
                            .iter()
                            .filter_map(|&p| {
                                self.weights().get(&(p, a)).map(|w| MirtEdgeRef {
                                    id: (p, a),
                                    source: p,
                                    target: a,
                                    weight: *w,
                                })
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                edges.sort_unstable_by_key(|e| e.source);
                edges.into_iter()
            }
        }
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

    #[test]
    fn node_count_edges_and_holes() {
        use super::*;
        use crate::constraints::Dag;
        use crate::model::Node;

        // Ids {1, 3}: hole at 2 from the start (no remove_node needed).
        let mut g: Graph<Dag, Node, f64> = Graph::new();
        for id in [1, 3] {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link_weighted(1, 3, 7.0).unwrap();

        assert_eq!(g.node_count(), 2);
        assert_eq!(g.node_bound(), 4); // max id 3 + 1, holes included

        // Outgoing edges of 1: the single weighted edge (1, 3).
        let out: Vec<_> = (&g).edges(1).collect();
        assert_eq!(out.len(), 1);
        assert_eq!((out[0].source(), out[0].target()), (1, 3));
        assert_eq!(*out[0].weight(), 7.0);

        // Incoming edges of 3 via edges_directed.
        let inc: Vec<_> = (&g).edges_directed(3, Direction::Incoming).collect();
        assert_eq!(inc.len(), 1);
        assert_eq!((inc[0].source(), inc[0].target()), (1, 3));
        assert!((&g).edges_directed(1, Direction::Incoming).count() == 0);
        assert!((&g).edges(3).count() == 0);

        // Best-effort: unknown nodes yield empty iterators, no panic.
        assert!((&g).edges(99).count() == 0);
        assert!((&g).edges_directed(99, Direction::Outgoing).count() == 0);

        // A node_count-indexed petgraph algo (all_simple_paths) runs on a
        // holed graph: it only uses node_count() as a length bound.
        let paths: Vec<Vec<i64>> = petgraph::algo::all_simple_paths::<
            Vec<i64>,
            _,
            std::collections::hash_map::RandomState,
        >(&g, 1, 3, 0, None)
        .collect();
        assert_eq!(paths, vec![vec![1, 3]]);
    }
}
