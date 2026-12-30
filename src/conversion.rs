//! Conversions between owned petgraph graphs and constrained mirt graphs.
//!
//! The helpers in this module make identity mapping explicit. They are
//! intended for pipelines where a general graph is the source of truth and
//! validated mirt views are derived from it.
//!
//! - [`from_petgraph`] converts a complete `petgraph::Graph` and rejects any
//!   structure violating the requested mirt constraints.
//! - [`to_petgraph`] validates a mirt graph before converting it.
//! - [`project_petgraph`] builds an induced subgraph and returns crossing
//!   edges separately as [`BoundaryEdge`] values.
//!
//! The mirt id of a petgraph node is read from [`NodeData::id`]. Petgraph
//! edges are the source of truth during [`from_petgraph`]: the mirt graph is
//! built through the validated builder. Conversely, [`to_petgraph`] validates
//! the mirt graph first (fail-closed) and builds petgraph edges from the
//! graph adjacency ([`Graph::children`], chantier A2 note 126 — the payload
//! carries no adjacency anymore), requiring a weight for every link.
//!
//! Parallel edges cannot be represented by mirt. If both endpoints are kept,
//! they are rejected by [`GraphBuilder`]. Crossing parallel edges are preserved
//! in [`Projection::boundary_edges`]. `petgraph::StableGraph` is not covered by
//! this first API; projections are snapshots and are not updated automatically
//! when their source graph changes.
//!
//! # Classification and type inference
//!
//! [`crate::classify_raw_structure`] is tolerant and deduplicates links,
//! whereas these conversions are fail-closed. A successful classification thus
//! does not guarantee a successful conversion. When classifying a projection,
//! pass only the **induced** links whose two endpoints are kept.
//!
//! The constraint parameter `C` appears only in the return type of
//! [`from_petgraph`] and [`project_petgraph`]. Annotate the result type or use
//! a turbofish, for example `from_petgraph::<Dag, _, _, i64>(&graph)`.

use std::collections::HashSet;

use petgraph::graph::NodeIndex;
use petgraph::visit::EdgeRef;

use crate::builder::{BuildError, GraphBuilder};
use crate::constraints::{Constraints, GlobalConstraints, Multitree};
use crate::index::IndexType;
use crate::model::{Graph, Node, NodeData};
use crate::petgraph_compat::PetgraphNodeIdError;
use crate::validation::ValidationError;

/// Bidirectional mapping between petgraph node indices and mirt node ids.
///
/// The mapping is bijective and contains exactly the nodes present in the
/// converted or projected graph. Excluded endpoints of [`BoundaryEdge`] values
/// therefore intentionally have no entry in this map.
///
/// This is a snapshot. Rebuild it after `compact_ids`, `meld`, or any other
/// operation that changes node ids or replaces the source graph.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IdMap<Ix: IndexType = i64> {
    mirt_to_petgraph: std::collections::HashMap<Ix, NodeIndex>,
    petgraph_to_mirt: std::collections::HashMap<NodeIndex, Ix>,
}

impl<Ix: IndexType> IdMap<Ix> {
    fn insert(&mut self, petgraph: NodeIndex, mirt: Ix) {
        debug_assert!(!self.petgraph_to_mirt.contains_key(&petgraph));
        debug_assert!(!self.mirt_to_petgraph.contains_key(&mirt));
        self.petgraph_to_mirt.insert(petgraph, mirt);
        self.mirt_to_petgraph.insert(mirt, petgraph);
    }

    /// Returns the mirt id associated with a petgraph node index.
    #[must_use]
    pub fn mirt_id(&self, petgraph: NodeIndex) -> Option<Ix> {
        self.petgraph_to_mirt.get(&petgraph).copied()
    }

    /// Returns the petgraph node index associated with a mirt id.
    #[must_use]
    pub fn petgraph_index(&self, mirt: Ix) -> Option<NodeIndex> {
        self.mirt_to_petgraph.get(&mirt).copied()
    }

    /// Number of mapped nodes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.petgraph_to_mirt.len()
    }

    /// Returns `true` when no node is mapped.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.petgraph_to_mirt.is_empty()
    }

    /// Iterates over `(petgraph index, mirt id)` pairs in ascending petgraph
    /// index order.
    #[must_use]
    pub fn iter(&self) -> std::vec::IntoIter<(NodeIndex, Ix)> {
        let mut pairs: Vec<(NodeIndex, Ix)> = self
            .petgraph_to_mirt
            .iter()
            .map(|(&petgraph, &mirt)| (petgraph, mirt))
            .collect();
        pairs.sort_unstable_by_key(|(petgraph, _)| *petgraph);
        pairs.into_iter()
    }
}

/// An edge crossing the cut of a [`Projection`].
///
/// Endpoints are indices in the **source** petgraph graph. The edge is not
/// inserted in the projected mirt graph; it is returned here so callers can
/// preserve or explicitly handle the connection with the excluded region.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryEdge<E> {
    /// Edge origin in the source petgraph graph.
    pub source: NodeIndex,
    /// Edge destination in the source petgraph graph.
    pub target: NodeIndex,
    /// Cloned weight of the source edge.
    pub weight: E,
}

/// Result of an induced petgraph-to-mirt projection.
#[non_exhaustive]
pub struct Projection<C: Constraints = Multitree, N = Node, E = (), Ix: IndexType = i64> {
    /// Validated induced subgraph. Only edges whose two endpoints were kept
    /// are inserted.
    pub graph: Graph<C, N, E, Ix>,
    /// Mapping for the nodes present in [`Projection::graph`].
    pub id_map: IdMap<Ix>,
    /// Edges with exactly one kept endpoint, in deterministic endpoint order.
    /// Edges with two excluded endpoints are omitted.
    pub boundary_edges: Vec<BoundaryEdge<E>>,
}

impl<C, N, E, Ix> std::fmt::Debug for Projection<C, N, E, Ix>
where
    C: Constraints,
    N: NodeData<Ix> + std::fmt::Debug,
    E: std::fmt::Debug,
    Ix: IndexType,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Projection")
            .field("graph", &self.graph)
            .field("id_map", &self.id_map)
            .field("boundary_edges", &self.boundary_edges)
            .finish()
    }
}

/// Error returned by petgraph/mirt conversion and projection helpers.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ConversionError<Ix: IndexType = i64> {
    /// A requested petgraph node index does not exist in the source graph.
    #[error("unknown petgraph node index: {0:?}")]
    UnknownNode(NodeIndex),
    /// An adjacency link has no corresponding entry in the mirt weight table.
    /// Conversion refuses to drop the link or invent a default weight.
    #[error("missing weight for link {origin} -> {destination}")]
    MissingWeight {
        /// Link origin.
        origin: Ix,
        /// Link destination.
        destination: Ix,
    },
    /// The requested mirt constraints rejected the converted structure.
    #[error(transparent)]
    Build(#[from] BuildError<Ix>),
    /// The source mirt graph did not pass whole-graph validation.
    #[error(transparent)]
    Validation(#[from] ValidationError<Ix>),
    /// A payload node id is not representable as a `usize` petgraph node
    /// index (negative signed id, or id too large for the platform): the
    /// produced mirt graph would fail fast in petgraph node-indexed
    /// algorithms (finding F5, vault note 119). Rejected at the conversion
    /// boundary so every graph produced here satisfies the petgraph
    /// node-index contract.
    #[error(transparent)]
    PetgraphNodeId(#[from] PetgraphNodeIdError<Ix>),
}

/// Result of [`from_petgraph`]: `(mirt graph, id map)` on success.
pub type MirtConversion<C, N, E, Ix> = Result<(Graph<C, N, E, Ix>, IdMap<Ix>), ConversionError<Ix>>;

/// Result of [`to_petgraph`]: `(petgraph graph, id map)` on success.
pub type PetgraphConversion<N, E, Ix> =
    Result<(petgraph::Graph<N, E>, IdMap<Ix>), ConversionError<Ix>>;

/// Converts a complete owned petgraph graph into a validated mirt graph.
///
/// The returned [`IdMap`] connects source petgraph indices to mirt ids read
/// from [`NodeData::id`]. Payloads and edge weights are cloned. Payload
/// adjacency is cleared and rebuilt from petgraph edges.
///
/// The function is fail-closed: duplicate payload ids, parallel edges,
/// self-loops, cycles, diamonds forbidden by `C`, domain-rule violations,
/// and payload ids not representable as petgraph node indices (negative or
/// too large for `usize` — see [`PetgraphNodeIdError`]) return an error
/// instead of a partial graph.
///
/// # Examples
///
/// ```
/// use mirt_core::{from_petgraph, Dag, Graph, Node};
///
/// let mut petgraph = petgraph::Graph::new();
/// let a = petgraph.add_node(Node::new(10, "a"));
/// let b = petgraph.add_node(Node::new(20, "b"));
/// petgraph.add_edge(a, b, ());
///
/// let (graph, map): (Graph<Dag, Node, (), i64>, _) = from_petgraph(&petgraph).unwrap();
/// assert!(graph.has_child(10, 20));
/// assert_eq!(map.mirt_id(a), Some(10));
/// assert_eq!(map.petgraph_index(20), Some(b));
/// ```
pub fn from_petgraph<C, N, E, Ix>(graph: &petgraph::Graph<N, E>) -> MirtConversion<C, N, E, Ix>
where
    C: GlobalConstraints,
    N: NodeData<Ix> + Clone,
    E: Clone,
    Ix: IndexType,
{
    let mut nodes: Vec<NodeIndex> = graph.node_indices().collect();
    nodes.sort_unstable();
    let projection = project_petgraph::<C, N, E, Ix>(graph, &nodes)?;
    debug_assert!(projection.boundary_edges.is_empty());
    Ok((projection.graph, projection.id_map))
}

/// Converts a validated mirt graph into an owned petgraph graph.
///
/// Nodes are inserted in ascending mirt id order and edges in ascending
/// `(origin, destination)` order. The returned [`IdMap`] connects original
/// mirt ids to the new petgraph indices. Payloads and weights are cloned.
///
/// [`Graph::validate_global`] runs first. Edges are then read from the graph
/// adjacency ([`Graph::children`], chantier A2 note 126), not only from the
/// weight table. If an adjacency link has no
/// weight, [`ConversionError::MissingWeight`] is returned rather than dropping
/// the edge or inventing a default. No petgraph graph is returned for an
/// incoherent or constraint-violating mirt input.
///
/// Round-trips preserve graph structure, ids and weights, but do not promise
/// to preserve the insertion order of the adjacency lists. Compare sorted
/// adjacency or canonical hashes rather than graph equality.
///
/// The output petgraph graph is a snapshot: subsequent mutations of the mirt
/// graph do not update it. Treat petgraph edges as the source of truth when
/// converting back with [`from_petgraph`].
///
/// This direction is **not** subject to the petgraph node-index contract:
/// the output uses dense petgraph indices and mirt ids live only in the
/// payloads and the [`IdMap`] (hash-map keys), so any mirt id — including
/// negative ones — converts. The contract applies to the mirt graphs
/// *produced* by [`from_petgraph`] and [`project_petgraph`], which reject
/// unrepresentable payload ids ([`ConversionError::PetgraphNodeId`]).
pub fn to_petgraph<C, N, E, Ix>(graph: &Graph<C, N, E, Ix>) -> PetgraphConversion<N, E, Ix>
where
    C: GlobalConstraints,
    N: NodeData<Ix> + Clone,
    E: Clone,
    Ix: IndexType,
{
    // validate_global now checks weights in both directions; map its
    // MissingWeight to this error's own variant to preserve the public
    // error contract (exact-variant assertions in the test suite).
    if let Err(error) = graph.validate_global() {
        return Err(match error {
            ValidationError::MissingWeight { from, to } => ConversionError::MissingWeight {
                origin: from,
                destination: to,
            },
            other => ConversionError::Validation(other),
        });
    }

    let mut output = petgraph::Graph::new();
    let mut id_map = IdMap::default();

    let mut nodes: Vec<(Ix, &N)> = graph
        .nodes()
        .iter()
        .map(|(&id, payload)| (id, payload))
        .collect();
    nodes.sort_unstable_by_key(|(id, _)| *id);
    for (id, payload) in nodes {
        let index = output.add_node(payload.clone());
        id_map.insert(index, id);
    }

    // Adjacency is the link source of truth. validate_global now guarantees
    // every link carries a weight entry (link -> weight direction); the
    // ok_or below is defense-in-depth and unreachable on a validated graph.
    let mut edges: Vec<(Ix, Ix, &E)> = Vec::new();
    for &origin in graph.nodes().keys() {
        for &destination in graph.children(origin) {
            let weight =
                graph
                    .edge_weight(origin, destination)
                    .ok_or(ConversionError::MissingWeight {
                        origin,
                        destination,
                    })?;
            edges.push((origin, destination, weight));
        }
    }
    edges.sort_unstable_by_key(|(origin, destination, _)| (*origin, *destination));
    for (origin, destination, weight) in edges {
        let source = id_map
            .petgraph_index(origin)
            .ok_or(ValidationError::DanglingLink {
                from: origin,
                to: destination,
            })?;
        let target = id_map
            .petgraph_index(destination)
            .ok_or(ValidationError::DanglingLink {
                from: origin,
                to: destination,
            })?;
        output.add_edge(source, target, weight.clone());
    }

    Ok((output, id_map))
}

/// Builds an induced mirt subgraph from selected petgraph nodes.
///
/// `keep` is deduplicated and sorted internally. Every selected index must
/// exist in `graph`. The projected graph contains selected nodes and only
/// edges whose two endpoints are selected. Every edge with exactly one
/// selected endpoint is returned in [`Projection::boundary_edges`], with its
/// original petgraph endpoints and cloned weight; edges with no selected
/// endpoint are omitted.
///
/// As in [`from_petgraph`], mirt ids come from [`NodeData::id`], payload
/// adjacency is rebuilt from petgraph edges, and any constraint violation,
/// internal parallel edge, or kept payload id not representable as a
/// petgraph node index ([`ConversionError::PetgraphNodeId`]) rejects the
/// whole projection. Only kept nodes are id-checked: excluded endpoints
/// never enter the mirt graph.
pub fn project_petgraph<C, N, E, Ix>(
    graph: &petgraph::Graph<N, E>,
    keep: &[NodeIndex],
) -> Result<Projection<C, N, E, Ix>, ConversionError<Ix>>
where
    C: GlobalConstraints,
    N: NodeData<Ix> + Clone,
    E: Clone,
    Ix: IndexType,
{
    let mut kept = Vec::with_capacity(keep.len());
    let mut seen = HashSet::with_capacity(keep.len());
    for &node in keep {
        if graph.node_weight(node).is_none() {
            return Err(ConversionError::UnknownNode(node));
        }
        if seen.insert(node) {
            kept.push(node);
        }
    }
    kept.sort_unstable();
    let kept_set: HashSet<NodeIndex> = kept.iter().copied().collect();

    let mut builder = GraphBuilder::<C, N, E, Ix>::new();
    let mut id_map = IdMap::default();
    for &node in &kept {
        let payload = graph
            .node_weight(node)
            .ok_or(ConversionError::UnknownNode(node))?;
        let id = payload.id();
        // Fail-closed on the petgraph node-index contract (F5, note 119): a
        // payload id that does not survive the usize round-trip (negative,
        // or too large for the platform) would make the produced graph fail
        // fast in petgraph node-indexed algorithms — reject it here, at the
        // conversion boundary. Only kept nodes are checked: excluded
        // endpoints never enter the mirt graph.
        if !id.is_representable_as_index() {
            return Err(PetgraphNodeIdError::UnrepresentableId { id }.into());
        }
        // Chantier A2: payloads carry no adjacency to clear; the builder's
        // `add_node` inserts a fresh empty `adj` entry.
        let payload = payload.clone();
        builder.add_node(payload)?;
        id_map.insert(node, id);
    }

    let mut internal_edges = Vec::new();
    let mut crossing_edges = Vec::new();
    for edge in graph.edge_references() {
        let source = edge.source();
        let target = edge.target();
        let edge_data = (source, target, edge.weight().clone());
        match (kept_set.contains(&source), kept_set.contains(&target)) {
            (true, true) => internal_edges.push(edge_data),
            (true, false) | (false, true) => crossing_edges.push(edge_data),
            (false, false) => {}
        }
    }
    internal_edges.sort_by_key(|(source, target, _)| (source.index(), target.index()));
    crossing_edges.sort_by_key(|(source, target, _)| (source.index(), target.index()));

    for (source, target, weight) in internal_edges {
        let origin = id_map
            .mirt_id(source)
            .ok_or(ConversionError::UnknownNode(source))?;
        let destination = id_map
            .mirt_id(target)
            .ok_or(ConversionError::UnknownNode(target))?;
        builder.link_weighted(origin, destination, weight);
    }

    let graph = builder.build()?;
    let boundary_edges = crossing_edges
        .into_iter()
        .map(|(source, target, weight)| BoundaryEdge {
            source,
            target,
            weight,
        })
        .collect();

    Ok(Projection {
        graph,
        id_map,
        boundary_edges,
    })
}

/// Unit tests for the fail-closed `to_petgraph` refusal paths on incoherent
/// graphs. Chantier A2 (note 126): restored from `tests/conversion.rs` —
/// integration tests cannot build incoherent graphs anymore (the payload
/// carries no adjacency), so the fixtures are rebuilt through the
/// crate-private `adj_mut_raw` bypass. Assertions unchanged.
#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::constraints::Dag;

    type MirtDag = Graph<Dag, Node, i32, i64>;

    /// Restored from tests/conversion.rs (chantier A2, note 126): a symmetric
    /// weightless link built through the raw adjacency bypass.
    #[test]
    fn to_petgraph_rejects_an_adjacency_link_without_weight() {
        let mut graph: MirtDag = Graph::new();
        graph.add_node(Node::new(1, "a"));
        graph.add_node(Node::new(2, "b"));
        graph.adj_mut_raw(1).unwrap().children.push(2);
        graph.adj_mut_raw(2).unwrap().parents.push(1);

        // Whole-graph validation now checks both weight directions: the
        // weightless link is refused with the structured error...
        assert_eq!(
            graph.validate_global(),
            Err(ValidationError::MissingWeight { from: 1, to: 2 })
        );
        // ...and conversion maps it to its own public variant (exact contract).
        let error = to_petgraph(&graph).unwrap_err();
        assert_eq!(
            error,
            ConversionError::MissingWeight {
                origin: 1,
                destination: 2,
            }
        );
    }

    /// Restored from tests/conversion.rs (chantier A2, note 126): a dangling
    /// parent backlink built through the raw adjacency bypass.
    #[test]
    fn to_petgraph_rejects_an_incoherent_mirt_graph() {
        let mut graph: MirtDag = Graph::new();
        graph.add_node(Node::new(1, "a"));
        graph.add_node(Node::new(2, "b"));
        graph.link_weighted(1, 2, 10).unwrap();
        graph.adj_mut_raw(2).unwrap().parents.push(99);

        let error = to_petgraph(&graph).unwrap_err();
        assert!(matches!(error, ConversionError::Validation(_)));
    }
}
