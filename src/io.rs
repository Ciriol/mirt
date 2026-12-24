//! Readers (import) for external graph formats. Available with the
//! `node-link-json` feature (optional, to keep the default build
//! dependency-free).
//!
//! Currently: node-link JSON ([`Graph::from_node_link_json`]), the symmetric
//! counterpart of [`Graph::to_node_link_json`]. A GraphML reader is planned
//! (issue #42) — it requires an XML parser dependency, to be justified
//! explicitly per AGENTS.md before being added.
//!
//! All readers are **fail-closed**: every imported link goes through the
//! usual validation ([`Graph::link_weighted`]), so an input that violates
//! the graph's `Constraints` (cycle, diamond, unknown endpoint) is rejected
//! with a structured error instead of producing an invalid graph. This is
//! the re-arbitration of issue #15 for the reader path: the raw
//! `Deserialize` derive stays unvalidated for backward compatibility (see
//! the security note on [`Graph`]), but readers validate at import time.

use crate::constraints::Constraints;
use crate::index::IndexType;
use crate::model::{Graph, LinkError, NodeData};

/// Error returned by [`Graph::from_node_link_json`].
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum NodeLinkError<Ix: IndexType = i64> {
    /// Malformed JSON or schema mismatch (missing/ wrongly-typed fields).
    #[error("invalid node-link JSON: {0}")]
    Json(#[from] serde_json::Error),
    /// The same node id appears twice in the `nodes` array.
    #[error("duplicate node id in node-link JSON: {0:?}")]
    DuplicateNode(Ix),
    /// An imported link violates the graph's constraints or references an
    /// unknown endpoint — the import is rejected (fail-closed).
    #[error("imported link rejected: {0}")]
    InvalidLink(#[from] LinkError<Ix>),
}

/// Serde mirror of the node-link JSON format written by
/// [`Graph::to_node_link_json`]: `{"nodes":[{"id":..,"label":..}],"links":[{"source":..,"target":..}]}`.
/// Unknown fields are ignored (serde default), so networkx-style exports
/// with extra attributes are accepted.
#[derive(serde::Deserialize)]
struct NodeLinkDoc {
    nodes: Vec<NodeLinkNode>,
    links: Vec<NodeLinkLink>,
}

#[derive(serde::Deserialize)]
struct NodeLinkNode {
    id: usize,
    label: Option<String>,
}

#[derive(serde::Deserialize)]
struct NodeLinkLink {
    source: usize,
    target: usize,
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Reads a graph from node-link JSON (the format written by
    /// [`Graph::to_node_link_json`], also accepted from networkx
    /// `node_link_data` exports: extra fields are ignored).
    ///
    /// Format: `{"nodes":[{"id":1,"label":"..."}],"links":[{"source":1,"target":2}]}`.
    /// Node ids must be non-negative integers (they are converted with
    /// [`IndexType::from_usize`]).
    ///
    /// **Payload construction is delegated to `make_payload`** (called with
    /// `(id, label)` for each node, `label` defaulting to `""`): the format
    /// stores labels as opaque strings — [`Graph::to_node_link_json`] writes
    /// the payload's `Debug` representation — so a generic payload cannot be
    /// reconstructed from the label alone. Pass e.g. `|id, label|
    /// Node::new(id, label)` for the default payload (structural
    /// round-trip: ids and links are preserved, labels are the Debug
    /// strings), or map real-data attributes to your domain payload.
    ///
    /// **Fail-closed**: nodes are added in file order (duplicate ids are
    /// rejected with [`NodeLinkError::DuplicateNode`]) and every link goes
    /// through [`Graph::link_weighted`] with the default weight (`E:
    /// Default` — this format does not carry weights), so cycles, diamonds
    /// (under strict multitree constraints) and unknown endpoints are
    /// rejected with [`NodeLinkError::InvalidLink`]. No partial graph is
    /// ever returned. Like `link_weighted`, constraint validation is skipped
    /// under the `unchecked` feature — do not use that feature when reading
    /// untrusted input.
    ///
    /// Ref: networkx `node_link_data` / `readwrite.json_graph.node_link`.
    pub fn from_node_link_json(
        json: &str,
        make_payload: impl Fn(Ix, &str) -> N,
    ) -> Result<Graph<C, N, E, Ix>, NodeLinkError<Ix>>
    where
        N: Clone,
        E: Clone + Default,
    {
        let doc: NodeLinkDoc = serde_json::from_str(json)?;
        let mut g: Graph<C, N, E, Ix> = Graph::new();
        for node in &doc.nodes {
            let id = Ix::from_usize(node.id);
            if g.nodes().contains_key(&id) {
                return Err(NodeLinkError::DuplicateNode(id));
            }
            let label = node.label.as_deref().unwrap_or("");
            g.add_node(make_payload(id, label));
        }
        for link in &doc.links {
            let source = Ix::from_usize(link.source);
            let target = Ix::from_usize(link.target);
            g.link_weighted(source, target, E::default())
                .map_err(NodeLinkError::InvalidLink)?;
        }
        Ok(g)
    }
}
