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
//! **Directed vs undirected**: `&Graph` keeps its directed semantics and
//! `IntoNeighbors` yields **outgoing** neighbors only. Algorithms with
//! *undirected* semantics (`bridges`, matchings, coloring,
//! `is_bipartite_undirected`, `min_spanning_tree`, `articulation_points`, …)
//! must use [`Graph::try_undirected`], which validates compact ids, coherent
//! weights/adjacencies and a simple undirected graph before returning
//! petgraph's `UndirectedAdaptor`. Graphs whose stable ids contain holes
//! (e.g. after `remove_node`) can use [`Graph::try_undirected_compacted`],
//! which compacts a copy and maps algorithm results back to the original
//! ids. Calling them directly on `&Graph` is not a verified undirected
//! projection.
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
//! Caveats (verified by compile + run against petgraph 0.8.3 on 2026-12-26,
//! see `tests/petgraph_compat.rs`, `tests/undirected.rs` and
//! `docs/petgraph-compat.md`):
//! - **Node ids must be representable as `usize` indices** (finding F5,
//!   vault note 119): a negative signed id *wraps* when widened
//!   (`-5i64 as usize` is huge) and an id too large for the platform
//!   *truncates*; node-indexed algorithms then panicked deep inside
//!   petgraph with an opaque allocation/bounds error. The [`NodeIndexable`]
//!   impl now **fails fast with a readable message** on such ids (the trait
//!   has no error channel, so this is a documented contract violation, not
//!   a recoverable error); validate beforehand with
//!   [`Graph::check_petgraph_node_ids`] to handle the violation instead of
//!   panicking. Only representability is checked — ids with holes are fine.
//!   Algorithms that never call `node_bound`/`to_index` (`kosaraju_scc`,
//!   `toposort`, `dijkstra`, `has_path_connecting`, …) key their maps by
//!   node id and keep working on any ids.
//! - `page_rank`, `k_shortest_path` and a direct `articulation_points(&graph)`
//!   call allocate by `node_count()` and index by `to_index()`: they require
//!   **compact ids** (0..n, e.g. after [`Graph::compact_ids`]) and may panic
//!   otherwise — the same sharp edge as petgraph's own `StableGraph`. Direct
//!   `articulation_points` also lacks valid undirected semantics on `&Graph`;
//!   use [`Graph::try_undirected`], which enforces compact ids and simple-graph
//!   coherence before node-indexed algorithms run on the view.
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

use std::collections::{HashMap, HashSet};

use petgraph::Directed;
use petgraph::Direction;
use petgraph::visit::{
    Data, EdgeRef, GraphBase, GraphProp, IntoEdgeReferences, IntoEdges, IntoEdgesDirected,
    IntoNeighbors, IntoNeighborsDirected, IntoNodeIdentifiers, IntoNodeReferences, NodeCount,
    NodeIndexable, NodeRef, UndirectedAdaptor, Visitable,
};

use crate::constraints::Constraints;
use crate::index::IndexType;
use crate::model::{Graph, NodeData};
use crate::validation::ValidationError;

/// Error returned by [`Graph::try_undirected`].
///
/// The view is fail-closed: invalid compact ids, incoherent adjacency or
/// weights, and edges that collapse onto the same undirected pair are
/// rejected before any petgraph algorithm can observe the graph.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum UndirectedError<Ix: IndexType = i64> {
    /// Node ids are not exactly the dense range `0..n`.
    #[error(
        "node ids must be exactly 0..n: expected {expected} at sorted position {index}, found {actual}"
    )]
    NonCompactIds {
        /// Zero-based position in the sorted node ids.
        index: usize,
        /// Id required at this position.
        expected: Ix,
        /// Id actually present at this position.
        actual: Ix,
    },
    /// Node storage, adjacency lists or weight entries are incoherent.
    #[error(transparent)]
    Validation(#[from] ValidationError<Ix>),
    /// An adjacency link has no corresponding edge weight.
    #[error("missing weight for link {origin} -> {destination}")]
    MissingWeight {
        /// Link origin.
        origin: Ix,
        /// Link destination.
        destination: Ix,
    },
    /// Two directed links collapse onto the same undirected pair.
    #[error("reciprocal links {a} -> {b} and {b} -> {a} collapse to one undirected edge")]
    ReciprocalEdges {
        /// Smaller endpoint of the normalized undirected pair.
        a: Ix,
        /// Larger endpoint of the normalized undirected pair.
        b: Ix,
    },
}

/// Error returned by [`Graph::check_petgraph_node_ids`]: a node id cannot
/// serve as a petgraph node index.
///
/// petgraph's node-indexed algorithms allocate by
/// [`NodeIndexable::node_bound`] and index by [`NodeIndexable::to_index`];
/// an id that does not survive the `usize` round-trip wraps or truncates
/// and makes those algorithms panic deep inside petgraph with an opaque
/// allocation/bounds error (finding F5, vault note 119).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PetgraphNodeIdError<Ix: IndexType = i64> {
    /// The id does not survive the `usize` round-trip
    /// (`Ix::from_usize(id.to_usize()) != id`, see
    /// [`IndexType::is_representable_as_index`]): a negative signed id
    /// (wraps when widened) or an id too large for the platform's `usize`
    /// (truncates).
    #[error(
        "node id {id} is not representable as a usize node index (negative or too large for this platform); petgraph node-indexed algorithms require representable ids — use non-negative ids or compact them"
    )]
    UnrepresentableId {
        /// The offending node id.
        id: Ix,
    },
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Returns a fail-closed undirected view backed by petgraph's
    /// [`UndirectedAdaptor`].
    ///
    /// The source graph remains directed and unchanged; only this returned
    /// view has `GraphProp::EdgeType = Undirected`. Validation requires:
    ///
    /// - node ids exactly `0..n` (call [`Graph::compact_ids`] on a copy first
    ///   when stable ids contain holes, or use
    ///   [`Graph::try_undirected_compacted`] which does both and maps results
    ///   back to the original ids);
    /// - coherent node ids, parent/child backlinks and weight entries,
    ///   including a weight for every link;
    /// - a simple undirected graph: no self-loop, duplicate link or pair of
    ///   reciprocal directed links.
    ///
    /// Directed cycles of length greater than two are not rejected merely
    /// because they are cycles: this view intentionally ignores direction.
    /// Validation runs in expected **O(V log V + E log E)** time and O(V + E)
    /// temporary memory; it never allocates from the largest node id.
    ///
    /// Constructing the view imposes no bound on `E`. Algorithm bounds remain
    /// those of petgraph and of the visit impls: edge-consuming algorithms
    /// require `E: Copy`; spanning trees and `articulation_points` additionally
    /// require `N: Clone` and `E: Clone + PartialOrd`. Neighbor-only algorithms
    /// such as `greedy_matching` and `is_bipartite_undirected` also work with
    /// non-`Copy` weights. `page_rank` and `k_shortest_path` are not part of
    /// this view's verified surface; their documented usage remains directed
    /// `&Graph`.
    ///
    /// # Errors
    ///
    /// Returns [`UndirectedError`] on the first validation failure. No
    /// petgraph algorithm is called before validation succeeds.
    ///
    /// # Examples
    ///
    /// ```
    /// use mirt_core::{Dag, Graph, Node};
    /// use petgraph::algo::is_cyclic_undirected;
    ///
    /// let mut g: Graph<Dag, Node, ()> = Graph::new();
    /// for id in 0..3 {
    ///     g.add_node(Node::new(id, format!("n{id}")));
    /// }
    /// g.link(0, 1).expect("valid link");
    /// g.link(1, 2).expect("valid link");
    ///
    /// let view = g.try_undirected().expect("compact simple graph");
    /// assert!(!is_cyclic_undirected(view));
    /// ```
    pub fn try_undirected(&self) -> Result<UndirectedAdaptor<&Self>, UndirectedError<Ix>> {
        self.validate_undirected()?;
        Ok(UndirectedAdaptor(self))
    }

    /// Fail-closed validation shared by [`Graph::try_undirected`] and
    /// [`Graph::try_undirected_compacted`]: compact ids, coherence between
    /// adjacency lists and weights, and a simple undirected graph (no
    /// self-loop, duplicate link or reciprocal pair).
    fn validate_undirected(&self) -> Result<(), UndirectedError<Ix>> {
        self.check_compact_ids()?;
        self.validate_undirected_structure()
    }

    /// Compact-ids check alone, split out so [`Graph::try_undirected_compacted`]
    /// can validate the original (possibly holed) graph before renumbering
    /// and keep every error witness in the original id space.
    fn check_compact_ids(&self) -> Result<(), UndirectedError<Ix>> {
        // Check compactness before any node-indexed algorithm or allocation
        // derived from an id. Sorting is O(V log V), never O(max_id). Signed
        // negative ids sort before zero and fail here before `to_usize` wraps.
        for (index, &actual) in self.all_ids().iter().enumerate() {
            let expected = Ix::from_usize(index);
            if actual != expected {
                return Err(UndirectedError::NonCompactIds {
                    index,
                    expected,
                    actual,
                });
            }
        }
        Ok(())
    }

    /// Fail-closed check that every node id can serve as a petgraph node
    /// index: each id must survive the `usize` round-trip
    /// (`Ix::from_usize(id.to_usize()) == id`, see
    /// [`IndexType::is_representable_as_index`]).
    ///
    /// Negative signed ids **wrap** when widened to `usize` and ids too
    /// large for the platform **truncate**; petgraph's node-indexed
    /// algorithms (which allocate by [`NodeIndexable::node_bound`] and index
    /// by [`NodeIndexable::to_index`]: `tarjan_scc`, `is_cyclic_undirected`,
    /// `bellman_ford`, `spfa`, `johnson`, `min_spanning_tree`, matchings,
    /// …) would then panic deep inside petgraph with an opaque
    /// allocation/bounds error (finding F5, vault note 119). The
    /// [`NodeIndexable`] impl on `Graph` fails fast with a readable message
    /// when this check would fail — the trait has no error channel, so this
    /// validator is the way to *handle* the violation instead of panicking.
    ///
    /// Only representability is checked, not compactness: ids with holes
    /// (e.g. after [`Graph::remove_node`]) pass. Algorithms that
    /// additionally require compact ids (`page_rank`, `k_shortest_path`,
    /// direct `articulation_points`) keep their own documented requirement,
    /// and a representable but very large id still makes node-indexed
    /// algorithms allocate up to `max_id + 1` slots — the same sharp edge
    /// as petgraph's own `StableGraph`. Algorithms that never call
    /// `node_bound`/`to_index` (`kosaraju_scc`, `toposort`, `dijkstra`, …)
    /// key their maps by node id and work on any ids, representable or not.
    ///
    /// # Errors
    ///
    /// Returns [`PetgraphNodeIdError::UnrepresentableId`] with the first
    /// offending id in ascending order (deterministic witness).
    ///
    /// # Examples
    ///
    /// ```
    /// use mirt_core::model::{Graph, Node};
    ///
    /// let mut g: Graph = Graph::new();
    /// g.add_node(Node::new(-5, "neg"));
    /// assert!(g.check_petgraph_node_ids().is_err());
    ///
    /// let mut ok: Graph = Graph::new();
    /// ok.add_node(Node::new(1, "a"));
    /// ok.add_node(Node::new(3, "b")); // hole: representable, not compact
    /// assert!(ok.check_petgraph_node_ids().is_ok());
    /// ```
    pub fn check_petgraph_node_ids(&self) -> Result<(), PetgraphNodeIdError<Ix>> {
        for &id in self.all_ids().iter() {
            if !id.is_representable_as_index() {
                return Err(PetgraphNodeIdError::UnrepresentableId { id });
            }
        }
        Ok(())
    }

    /// Coherence, weight and simple-graph checks, independent of id
    /// compactness: runnable on holed graphs so error witnesses stay in the
    /// caller's id space.
    fn validate_undirected_structure(&self) -> Result<(), UndirectedError<Ix>> {
        // Reuse the global coherence checks, but not their acyclicity step:
        // direction is meaningless for this view. In particular, a directed
        // three-cycle is a valid simple undirected triangle.
        // `validate_coherence` checks weights in both directions; its
        // MissingWeight is mapped to this error's own MissingWeight variant
        // to preserve the public error contract.
        match crate::validation::validate_coherence(self) {
            Ok(()) => {}
            Err(crate::validation::ValidationError::MissingWeight { from, to }) => {
                return Err(UndirectedError::MissingWeight {
                    origin: from,
                    destination: to,
                });
            }
            Err(other) => return Err(UndirectedError::Validation(other)),
        }

        // Adjacency links, sorted to keep the error witness deterministic
        // (coherence already rejected self-loops, duplicate directed links
        // and weightless links).
        // Chantier A3 (lot A3-1, arbitrage 2026-12-30 « cache local des
        // slices ») : itérer les entrées `adj` directement — l'ordre est sans
        // importance ici (`links` est trié juste après) — au lieu d'un get
        // HashMap par nœud via `children()` plus une allocation `Vec` par
        // nœud dans le `flat_map`.
        let mut links: Vec<(Ix, Ix)> = Vec::new();
        for (origin, a) in self.adj_entries() {
            links.extend(a.children.iter().map(|&destination| (*origin, destination)));
        }
        links.sort_unstable();

        // After normalization, only reciprocal directed pairs can still
        // collapse two edges onto one undirected edge.
        let mut undirected_pairs = HashSet::with_capacity(links.len());
        for &(a, b) in &links {
            let pair = if a <= b { (a, b) } else { (b, a) };
            if !undirected_pairs.insert(pair) {
                return Err(UndirectedError::ReciprocalEdges {
                    a: pair.0,
                    b: pair.1,
                });
            }
        }

        Ok(())
    }
}

/// Owned compacted copy of a graph, backing a fail-closed undirected view
/// when the stable ids contain holes (e.g. after [`Graph::remove_node`]) or
/// start at any value.
///
/// Constructed by [`Graph::try_undirected_compacted`], which clones the
/// graph, renumbers the copy densely to `0..n` (like [`Graph::compact_ids`])
/// and runs the same validation as [`Graph::try_undirected`] before any
/// petgraph algorithm can observe it. The original graph is left unchanged.
/// Results coming back in compact ids are mapped to the original ids with
/// [`CompactedUndirected::to_original`].
pub struct CompactedUndirected<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType = i64> {
    /// Compacted copy: ids exactly `0..n`, coherent and simple (validated at
    /// construction). Never exposed mutably, so the invariant keeps holding.
    graph: Graph<C, N, E, Ix>,
    /// Original id -> compact id (same contract as [`Graph::compact_ids`]).
    old_to_new: HashMap<Ix, Ix>,
    /// Compact id (used as index) -> original id.
    new_to_old: Vec<Ix>,
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> CompactedUndirected<C, N, E, Ix> {
    /// Returns the fail-closed undirected view over the compacted copy.
    ///
    /// Infallible: validation ran once at construction (see
    /// [`Graph::try_undirected_compacted`]) and the inner graph is never
    /// exposed mutably, so the compact-ids / coherence / simple-graph
    /// invariant still holds. The adaptor is `Copy`: bind it once and reuse
    /// it for several algorithms.
    #[must_use]
    pub fn view(&self) -> UndirectedAdaptor<&Graph<C, N, E, Ix>> {
        UndirectedAdaptor(&self.graph)
    }

    /// Read-only access to the compacted copy (ids exactly `0..n`).
    #[must_use]
    pub fn compacted_graph(&self) -> &Graph<C, N, E, Ix> {
        &self.graph
    }

    /// Original id -> compact id map, same contract as the map returned by
    /// [`Graph::compact_ids`].
    #[must_use]
    pub fn id_map(&self) -> &HashMap<Ix, Ix> {
        &self.old_to_new
    }

    /// Maps a compact id (as produced by petgraph algorithms run on
    /// [`CompactedUndirected::view`]) back to the original id. Returns `None`
    /// for ids outside `0..n`.
    #[must_use]
    pub fn to_original(&self, compact: Ix) -> Option<Ix> {
        self.new_to_old.get(compact.to_usize()).copied()
    }

    /// Maps an original id to its compact id. Returns `None` if the id is
    /// not in the graph.
    #[must_use]
    pub fn to_compact(&self, original: Ix) -> Option<Ix> {
        self.old_to_new.get(&original).copied()
    }
}

impl<C: Constraints, N: NodeData<Ix> + Clone, E: Clone, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Returns an owned compacted copy of this graph plus the id maps,
    /// backing a fail-closed undirected view when the stable ids contain
    /// holes (e.g. after [`Graph::remove_node`]) or start at any value.
    ///
    /// This is the convenience counterpart of [`Graph::try_undirected`],
    /// which refuses non-compact ids: instead of cloning the graph and
    /// calling [`Graph::compact_ids`] by hand, this method does both, then
    /// validates the copy with the same fail-closed checks (coherence,
    /// weight for every link, simple undirected graph). The original graph
    /// is left unchanged; algorithm results in compact ids are mapped back
    /// with [`CompactedUndirected::to_original`].
    ///
    /// Cost: the structure validation on the original, one full clone, the
    /// `compact_ids` renumbering and a second full validation of the copy —
    /// expected O(V log V + E log E) overall, O(V + E) temporary memory.
    /// Requires `N: Clone` and `E: Clone` for the copy.
    ///
    /// # Errors
    ///
    /// Returns [`UndirectedError`] on the first validation failure, exactly
    /// like [`Graph::try_undirected`]: incoherent input is refused by the
    /// strict [`Graph::try_compact_ids`] step rather than silently dropped.
    /// Every error witness is expressed in the **original** id space, since
    /// the structure is validated before any renumbering.
    ///
    /// # Examples
    ///
    /// ```
    /// use mirt_core::{Dag, Graph, Node};
    /// use petgraph::algo::is_cyclic_undirected;
    ///
    /// let mut g: Graph<Dag, Node, ()> = Graph::new();
    /// for id in 0..4 {
    ///     g.add_node(Node::new(id, format!("n{id}")));
    /// }
    /// g.link(0, 1).expect("valid link");
    /// g.link(1, 2).expect("valid link");
    /// g.link(2, 3).expect("valid link");
    /// g.remove_node(1).expect("existing node"); // hole: ids {0, 2, 3}
    ///
    /// // try_undirected refuses the holed ids…
    /// assert!(g.try_undirected().is_err());
    /// // …while the helper compacts a copy and maps results back.
    /// let compacted = g.try_undirected_compacted().expect("valid copy");
    /// let view = compacted.view();
    /// assert!(!is_cyclic_undirected(view));
    /// assert_eq!(compacted.to_original(1), Some(2));
    /// ```
    pub fn try_undirected_compacted(
        &self,
    ) -> Result<CompactedUndirected<C, N, E, Ix>, UndirectedError<Ix>> {
        // Validate the original first: every error witness stays in the
        // original id space, and a coherent simple graph stays coherent and
        // simple through the renumbering.
        self.validate_undirected_structure()?;
        let mut copy = self.clone();
        // Strict renumbering: incoherent input is refused, never silently
        // dropped (ValidationError converts into UndirectedError::Validation).
        let old_to_new = copy.try_compact_ids()?;
        // Invert the map so results in compact ids map back to original ids.
        // `compact_ids` guarantees a bijection onto 0..n, so every slot is
        // written exactly once and the indexing cannot go out of bounds.
        let mut new_to_old = vec![Ix::default(); old_to_new.len()];
        for (&original, &compact) in &old_to_new {
            new_to_old[compact.to_usize()] = original;
        }
        // Defense in depth: re-run the full validation on the compacted copy
        // (compactness now holds by construction).
        copy.validate_undirected()?;
        Ok(CompactedUndirected {
            graph: copy,
            old_to_new,
            new_to_old,
        })
    }
}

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

/// `usize` node index for `id`, or an immediate, readable panic when the id
/// is not representable (see [`Graph::check_petgraph_node_ids`]).
///
/// petgraph's `NodeIndexable` trait has no error channel, so an
/// unrepresentable id is a **contract violation**: this fail-fast replaces
/// the opaque deep panic petgraph would otherwise produce (capacity
/// overflow / out-of-bounds index inside petgraph's own allocations,
/// finding F5 — vault note 119).
fn node_index_or_panic<Ix: IndexType>(id: Ix) -> usize {
    assert!(
        id.is_representable_as_index(),
        "mirt petgraph-compat: node id {id} is not representable as a usize node index (negative or too large for this platform); call Graph::check_petgraph_node_ids() to validate beforehand, or use non-negative/compacted ids — petgraph node-indexed algorithms cannot index this id"
    );
    id.to_usize()
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> NodeIndexable for Graph<C, N, E, Ix> {
    /// Upper bound on node indices: `max_id + 1`, not the node count, so the
    /// petgraph contract `to_index(a) < node_bound()` holds with stable ids
    /// and the holes left by `remove_node`.
    ///
    /// **Fail-fast contract** (F5, note 119): panics immediately with a
    /// readable message when a node id is not representable as a `usize`
    /// index (negative signed id or too large for the platform) — use
    /// [`Graph::check_petgraph_node_ids`] to handle the violation without
    /// panicking. Also panics with a readable message when `max_id + 1`
    /// overflows `usize`. The trait has no error channel, so these panics
    /// replace the opaque deep allocation/bounds panics petgraph would
    /// otherwise produce.
    fn node_bound(&self) -> usize {
        let max = self.nodes().keys().map(|&id| node_index_or_panic(id)).max();
        match max {
            None => 0,
            Some(m) => match m.checked_add(1) {
                Some(bound) => bound,
                None => panic!(
                    "mirt petgraph-compat: node_bound overflow — largest node index {m} + 1 does not fit in usize; compact the ids (Graph::compact_ids) before running petgraph node-indexed algorithms"
                ),
            },
        }
    }

    /// `usize` index of `id`. Fail-fast: panics with a readable message when
    /// `id` is not representable (see [`Graph::check_petgraph_node_ids`])
    /// instead of wrapping silently and letting petgraph panic opaquely
    /// downstream.
    fn to_index(&self, id: Ix) -> usize {
        node_index_or_panic(id)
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
        let mut children = self.children(a).to_vec();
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
        let mut ids = match dir {
            petgraph::Direction::Outgoing => self.children(a).to_vec(),
            petgraph::Direction::Incoming => self.parents(a).to_vec(),
        };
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
            .children(a)
            .iter()
            .filter_map(|&c| {
                self.weights().get(&(a, c)).map(|w| MirtEdgeRef {
                    id: (a, c),
                    source: a,
                    target: c,
                    weight: *w,
                })
            })
            .collect::<Vec<_>>();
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
                    .parents(a)
                    .iter()
                    .filter_map(|&p| {
                        self.weights().get(&(p, a)).map(|w| MirtEdgeRef {
                            id: (p, a),
                            source: p,
                            target: a,
                            weight: *w,
                        })
                    })
                    .collect::<Vec<_>>();
                edges.sort_unstable_by_key(|e| e.source);
                edges.into_iter()
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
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

/// Moved from tests/undirected.rs (chantier A2, arbitrage #5): the
/// incoherent fixtures (missing weight, orphan weight, one-sided or dangling
/// adjacency, self-loop, duplicate link) need the crate-internal raw
/// adjacency bypass `adj_mut_raw` — the public API validates every link.
#[cfg(all(test, not(feature = "unchecked")))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod a2_moved_undirected_fixture_tests {
    use super::*;
    use crate::constraints::{Constraints, Dag};
    use crate::model::{Graph as MirtGraph, LinkError, Node, NodeData};
    use crate::{IndexType, ValidationError};

    type Mirt = MirtGraph<Dag, Node, i64>;

    fn graph_with_ids(ids: &[i64]) -> Mirt {
        let mut graph = Mirt::new();
        for &id in ids {
            graph.add_node(Node::new(id, format!("n{id}")));
        }
        graph
    }

    fn weighted_pair() -> Mirt {
        let mut graph = graph_with_ids(&[0, 1]);
        graph.link_weighted(0, 1, 7).unwrap();
        graph
    }

    #[derive(Debug, Clone, Copy)]
    struct AllowAny;

    impl Constraints for AllowAny {
        fn check_link<G: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
            _graph: &MirtGraph<G, N, E, Ix>,
            _origin: Ix,
            _destination: Ix,
        ) -> Result<(), LinkError<Ix>> {
            Ok(())
        }
    }

    #[test]
    #[allow(deprecated)] // the id-mismatch fixture intentionally uses get_mut
    fn rejects_incoherent_and_non_simple_graphs() {
        // Missing weight with otherwise symmetric adjacency.
        let mut missing_weight = graph_with_ids(&[0, 1]);
        missing_weight.adj_mut_raw(0).unwrap().children.push(1);
        missing_weight.adj_mut_raw(1).unwrap().parents.push(0);
        assert!(matches!(
            missing_weight.try_undirected(),
            Err(UndirectedError::MissingWeight {
                origin: 0,
                destination: 1
            })
        ));

        // Orphan weight after removing both adjacency sides.
        let mut orphan_weight = weighted_pair();
        orphan_weight
            .adj_mut_raw(0)
            .unwrap()
            .children
            .retain(|&c| c != 1);
        orphan_weight
            .adj_mut_raw(1)
            .unwrap()
            .parents
            .retain(|&p| p != 0);
        assert!(matches!(
            orphan_weight.try_undirected(),
            Err(UndirectedError::Validation(ValidationError::OrphanWeight {
                from: 0,
                to: 1
            }))
        ));

        // One-sided adjacency.
        let mut asymmetric = graph_with_ids(&[0, 1]);
        asymmetric.adj_mut_raw(0).unwrap().children.push(1);
        assert!(matches!(
            asymmetric.try_undirected(),
            Err(UndirectedError::Validation(
                ValidationError::AsymmetricLink { from: 0, to: 1 }
            ))
        ));

        // Dangling adjacency and payload/storage id mismatch.
        let mut dangling = graph_with_ids(&[0]);
        dangling.adj_mut_raw(0).unwrap().children.push(99);
        assert!(matches!(
            dangling.try_undirected(),
            Err(UndirectedError::Validation(ValidationError::DanglingLink {
                from: 0,
                to: 99
            }))
        ));
        let mut mismatched = graph_with_ids(&[0]);
        mismatched.get_mut(0).unwrap().set_id(4);
        assert!(matches!(
            mismatched.try_undirected(),
            Err(UndirectedError::Validation(
                ValidationError::NodeIdMismatch { key: 0, id: 4 }
            ))
        ));

        // Self-loop and duplicate directed adjacency.
        let mut self_loop = graph_with_ids(&[0]);
        self_loop.adj_mut_raw(0).unwrap().children.push(0);
        self_loop.adj_mut_raw(0).unwrap().parents.push(0);
        assert!(matches!(
            self_loop.try_undirected(),
            Err(UndirectedError::Validation(ValidationError::SelfLoop(0)))
        ));
        let mut duplicate = weighted_pair();
        duplicate.adj_mut_raw(0).unwrap().children.push(1);
        assert!(matches!(
            duplicate.try_undirected(),
            Err(UndirectedError::Validation(
                ValidationError::DuplicateLink { from: 0, to: 1 }
            ))
        ));

        // Reciprocal directed edges collapse onto one undirected pair.
        let mut reciprocal: MirtGraph<AllowAny, Node, i64> = MirtGraph::new();
        for id in 0..2 {
            reciprocal.add_node(Node::new(id, format!("n{id}")));
        }
        reciprocal.link_weighted(0, 1, 1).unwrap();
        reciprocal.link_weighted(1, 0, 2).unwrap();
        assert!(matches!(
            reciprocal.try_undirected(),
            Err(UndirectedError::ReciprocalEdges { a: 0, b: 1 })
        ));
    }

    #[test]
    fn compacted_helper_refuses_incoherent_and_non_simple_graphs() {
        // Missing weight on a holed graph: the witness stays in the ORIGINAL id
        // space because the structure is validated before any renumbering.
        let mut missing_weight = graph_with_ids(&[1, 3]);
        missing_weight.adj_mut_raw(1).unwrap().children.push(3);
        missing_weight.adj_mut_raw(3).unwrap().parents.push(1);
        assert!(matches!(
            missing_weight.try_undirected_compacted(),
            Err(UndirectedError::MissingWeight {
                origin: 1,
                destination: 3
            })
        ));

        // Orphan weight: refused, never silently dropped by the compaction.
        let mut orphan_weight = weighted_pair();
        orphan_weight
            .adj_mut_raw(0)
            .unwrap()
            .children
            .retain(|&c| c != 1);
        orphan_weight
            .adj_mut_raw(1)
            .unwrap()
            .parents
            .retain(|&p| p != 0);
        assert!(matches!(
            orphan_weight.try_undirected_compacted(),
            Err(UndirectedError::Validation(ValidationError::OrphanWeight {
                from: 0,
                to: 1
            }))
        ));

        // Dangling adjacency on a holed graph.
        let mut dangling = graph_with_ids(&[1]);
        dangling.adj_mut_raw(1).unwrap().children.push(99);
        assert!(matches!(
            dangling.try_undirected_compacted(),
            Err(UndirectedError::Validation(ValidationError::DanglingLink {
                from: 1,
                to: 99
            }))
        ));

        // Reciprocal directed edges on holed ids: witness in original ids.
        let mut reciprocal: MirtGraph<AllowAny, Node, i64> = MirtGraph::new();
        for id in [1, 3] {
            reciprocal.add_node(Node::new(id, format!("n{id}")));
        }
        reciprocal.link_weighted(1, 3, 1).unwrap();
        reciprocal.link_weighted(3, 1, 2).unwrap();
        assert!(matches!(
            reciprocal.try_undirected_compacted(),
            Err(UndirectedError::ReciprocalEdges { a: 1, b: 3 })
        ));
    }
}
