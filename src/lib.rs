//! # mirt-core — MIRT: **M**ultitree **I**s a **R**ecursive **T**ree
//!
//! 🇬🇧 English (this document) · 🇫🇷 [Version française du README / French README](https://github.com/Ciriol/mirt/blob/master/README.fr.md)
//!
//! A multitree is a DAG in which the subgraph reachable from any vertex induces
//! a tree — equivalently: no cycles, no "diamonds", and a unique directed path
//! between comparable nodes (Furnas & Zacks, CHI'94; Kirsh, CHI'94).
//!
//! This crate provides the in-memory model ([`model::Graph`]), the query /
//! manipulation / validation algorithms, weighted shortest paths
//! ([`shortest_path`]: Dijkstra / A*), dominators ([`dominators`]), centrality
//! measures ([`centrality`]: betweenness, closeness, harmonic, degree),
//! modularity scoring and community detection ([`community`]: modularity,
//! label propagation, Louvain), structural measures on the undirected
//! projection ([`structure`]: k-core, clustering, transitivity), a random
//! multitree generator ([`random`]) and — behind the `dates` feature — date
//! helpers (module `date`). Readers (import) live in the `io` module behind
//! the `node-link-json` and `graphml` features. It is a
//! general-purpose library: `Graph<C = Multitree, N = Node, E = ()>` is generic
//! over the link constraints, the node payload ([`model::NodeData`]) and the
//! edge weight, and the optional `petgraph-compat` feature plugs directed
//! `&Graph` traversal into the petgraph algorithm ecosystem.
//! **Warning:** `&Graph` yields *outgoing* neighbors only — petgraph
//! algorithms with *undirected* semantics must never be called directly on
//! it; use the fail-closed views `Graph::try_undirected()` (and
//! `Graph::try_undirected_compacted()` for stable ids with holes) instead —
//! see [undirected petgraph algorithms](#undirected-petgraph-algorithms).
//! The same
//! feature provides owned `petgraph::Graph` conversions and induced projections
//! with `IdMap` mapping in the `conversion` module. Raw node/link classification is available
//! through [`classify_raw_structure`]. The crate was originally extracted from
//! the `grit-rs` task manager, whose domain model is the default [`model::Node`] —
//! including its "date nodes stay rooted" rule, which is **opt-in** here via
//! [`constraints::DateRooted`] (`Graph<DateRooted<Multitree>>`).
//!
//! Scientific references: `docs/references.md`.
//!
//! # Example
//!
//! ```
//! use mirt_core::model::{Graph, Node};
//!
//! let mut g: Graph = Graph::new();
//! g.add_node(Node::new(1, "root"));
//! g.add_node(Node::new(2, "child"));
//! g.link(1, 2).unwrap();
//! assert!(g.is_ancestor(1, 2));
//! ```
//!
//! # Undirected petgraph algorithms
//!
//! (feature `petgraph-compat`) `&Graph` implements petgraph's `visit` traits
//! with **directed** semantics: `IntoNeighbors` yields *outgoing* neighbors
//! only. Running a petgraph algorithm with *undirected* semantics (`bridges`,
//! matchings, coloring, `is_bipartite_undirected`, `min_spanning_tree`, …)
//! directly on `&Graph` computes on the wrong graph, without any error.
//!
//! Always go through the fail-closed views: `Graph::try_undirected()`
//! (compact, simple graph) or `Graph::try_undirected_compacted()` (stable ids
//! with holes), which validate the graph before returning petgraph's
//! `UndirectedAdaptor`. Details: `docs/petgraph-compat.md`.

pub mod builder;
pub mod centrality;
pub mod community;
pub mod constraints;
#[cfg(feature = "petgraph-compat")]
pub mod conversion;
#[cfg(feature = "dates")]
pub mod date;
pub mod dominators;
pub mod entropy;
pub mod index;
#[cfg(any(feature = "node-link-json", feature = "graphml"))]
pub mod io;
pub mod model;
#[cfg(feature = "petgraph-compat")]
pub mod petgraph_compat;
mod projection;
pub mod random;
pub mod shortest_path;
pub mod sort;
pub mod structure;
pub mod transaction;
mod traversal;
pub mod validation;

pub use builder::{BuildError, BuildOp, GraphBuilder};
pub use community::ModularityError;
pub use constraints::{Constraints, Dag, DateRooted, GlobalConstraints, Multitree, UniquePath};
#[cfg(feature = "petgraph-compat")]
pub use conversion::{
    BoundaryEdge, ConversionError, IdMap, MirtConversion, PetgraphConversion, Projection,
    from_petgraph, project_petgraph, to_petgraph,
};
#[cfg(feature = "dates")]
pub use date::DateError;
pub use index::IndexType;
#[cfg(any(feature = "node-link-json", feature = "graphml"))]
pub use io::AutoImport;
#[cfg(feature = "graphml")]
pub use io::GraphMlError;
#[cfg(feature = "node-link-json")]
pub use io::NodeLinkError;
#[cfg(all(
    feature = "petgraph-compat",
    any(feature = "node-link-json", feature = "graphml")
))]
pub use io::RoutedImport;
pub use model::{
    CanonicalError, CanonicalForm, ConstraintClass, ContractError, DEFAULT_CANONICAL_WORK_LIMIT,
    Graph, LinkError, MAX_CANONICAL_NODES, Node, NodeData, NodeId, PayloadNode, PayloadUpdateError,
    Status, TopologicalSortsError, UnionError, classify_raw_structure,
};
#[cfg(feature = "petgraph-compat")]
pub use petgraph_compat::{CompactedUndirected, PetgraphNodeIdError, UndirectedError};
pub use shortest_path::ShortestPaths;
pub use transaction::{GraphTransaction, TxError};
pub use validation::ValidationError;
