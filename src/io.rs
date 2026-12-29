//! Readers (import) for external graph formats. Available behind optional
//! features, to keep the default build dependency-free:
//!
//! - `node-link-json`: node-link JSON (`Graph::from_node_link_json`),
//!   the symmetric counterpart of [`Graph::to_node_link_json`];
//! - `graphml`: GraphML (`Graph::from_graphml`), the symmetric
//!   counterpart of [`Graph::to_graphml`] (uses the optional `quick-xml`
//!   dependency, justified per AGENTS.md by issue #42).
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
use crate::model::{ConstraintClass, Graph, LinkError, NodeData};

// --- node-link JSON reader (feature `node-link-json`) ---

/// Error returned by [`Graph::from_node_link_json`].
#[cfg(feature = "node-link-json")]
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum NodeLinkError<Ix: IndexType = i64> {
    /// Malformed JSON or schema mismatch (missing/ wrongly-typed fields).
    #[error("invalid node-link JSON: {0}")]
    Json(#[from] serde_json::Error),
    /// The same node id appears twice in the `nodes` array.
    #[error("duplicate node id in node-link JSON: {0:?}")]
    DuplicateNode(Ix),
    /// A node or link id written in the file does not fit in the graph's
    /// `Ix` type (`IndexType::from_usize` would saturate it) — the import is
    /// rejected instead of silently importing the id under a saturated value.
    #[error("node-link JSON id {file_id} is out of range for the graph's index type")]
    IdOutOfRange {
        /// Id as written in the file.
        file_id: usize,
    },
    /// An imported link violates the graph's constraints or references an
    /// unknown endpoint — the import is rejected (fail-closed).
    #[error("imported link rejected: {0}")]
    InvalidLink(#[from] LinkError<Ix>),
    /// The payload built by `make_payload` violates the insertion contract
    /// (id different from the file id, or pre-filled adjacency) — the
    /// import is rejected (fail-closed).
    #[error("invalid node payload: {0}")]
    InvalidPayload(#[source] crate::validation::ValidationError<Ix>),
}

/// Serde mirror of the node-link JSON format written by
/// [`Graph::to_node_link_json`]: `{"nodes":[{"id":..,"label":..}],"links":[{"source":..,"target":..}]}`.
/// Unknown fields are ignored (serde default), so networkx-style exports
/// with extra attributes are accepted.
#[cfg(feature = "node-link-json")]
#[derive(serde::Deserialize)]
struct NodeLinkDoc {
    nodes: Vec<NodeLinkNode>,
    links: Vec<NodeLinkLink>,
}

#[cfg(feature = "node-link-json")]
#[derive(serde::Deserialize)]
struct NodeLinkNode {
    id: usize,
    label: Option<String>,
}

#[cfg(feature = "node-link-json")]
#[derive(serde::Deserialize)]
struct NodeLinkLink {
    source: usize,
    target: usize,
}

/// Convert a file id to `Ix`, rejecting ids that do not survive the
/// `from_usize`/`to_usize` round-trip: `from_usize` **saturates**, so beyond
/// the `Ix` range the conversion would silently produce a different id
/// (fail-closed instead: [`NodeLinkError::IdOutOfRange`]).
#[cfg(feature = "node-link-json")]
fn file_id_to_ix<Ix: IndexType>(file_id: usize) -> Result<Ix, NodeLinkError<Ix>> {
    let ix = Ix::from_usize(file_id);
    if ix.to_usize() != file_id {
        return Err(NodeLinkError::IdOutOfRange { file_id });
    }
    Ok(ix)
}

#[cfg(feature = "node-link-json")]
impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Reads a graph from node-link JSON (the format written by
    /// [`Graph::to_node_link_json`], also accepted from networkx
    /// `node_link_data` exports: extra fields are ignored).
    ///
    /// Format: `{"nodes":[{"id":1,"label":"..."}],"links":[{"source":1,"target":2}]}`.
    /// Node and link ids must be non-negative integers; each is converted
    /// with [`IndexType::from_usize`], and an id that does not survive the
    /// `from_usize`/`to_usize` round-trip (i.e. does not fit in `Ix`, since
    /// `from_usize` saturates) is rejected with
    /// [`NodeLinkError::IdOutOfRange`] instead of being silently imported
    /// under a saturated id.
    ///
    /// **Payload construction is delegated to `make_payload`** (called with
    /// `(id, label)` for each node, `label` defaulting to `""`): the format
    /// stores labels as opaque strings — [`Graph::to_node_link_json`] writes
    /// the payload's `Debug` representation — so a generic payload cannot be
    /// reconstructed from the label alone. Pass e.g. `|id, label|
    /// Node::new(id, label)` for the default payload (structural
    /// round-trip: ids and links are preserved, labels are the Debug
    /// strings), or map real-data attributes to your domain payload.
    /// The constructed payload must report the file id and carry no
    /// pre-filled adjacency ([`NodeLinkError::InvalidPayload`] otherwise):
    /// links are declared by the `links` array only.
    ///
    /// **Fail-closed**: nodes are added in file order (duplicate ids are
    /// rejected with [`NodeLinkError::DuplicateNode`], out-of-`Ix`-range ids
    /// with [`NodeLinkError::IdOutOfRange`]) and every link goes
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
            let id = file_id_to_ix(node.id)?;
            if g.nodes().contains_key(&id) {
                return Err(NodeLinkError::DuplicateNode(id));
            }
            let label = node.label.as_deref().unwrap_or("");
            let payload = make_payload(id, label);
            crate::validation::check_fresh_payload(id, &payload)
                .map_err(NodeLinkError::InvalidPayload)?;
            g.add_node(payload);
        }
        for link in &doc.links {
            let source = file_id_to_ix(link.source)?;
            let target = file_id_to_ix(link.target)?;
            g.link_weighted(source, target, E::default())
                .map_err(NodeLinkError::InvalidLink)?;
        }
        Ok(g)
    }
}

// --- GraphML reader (feature `graphml`) ---

/// Error returned by [`Graph::from_graphml`].
#[cfg(feature = "graphml")]
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum GraphMlError<Ix: IndexType = i64> {
    /// Malformed XML (parser or attribute error).
    #[error("invalid GraphML XML: {0}")]
    Xml(String),
    /// A `<node>` is missing its required `id` attribute, or an `<edge>`
    /// is missing `source`/`target`.
    #[error("GraphML <{element}> is missing the required `{attribute}` attribute")]
    MissingAttribute {
        /// Element name (`node` or `edge`).
        element: &'static str,
        /// Attribute name (`id`, `source` or `target`).
        attribute: &'static str,
    },
    /// The same node id appears twice in the document.
    #[error("duplicate node id in GraphML: {0:?}")]
    DuplicateNode(String),
    /// The document declares more `<node>` elements than the graph's `Ix`
    /// type can represent: sequential internal ids would saturate and
    /// silently replace earlier nodes — the import is rejected (fail-closed).
    #[error("GraphML declares {declared} nodes, more than the graph's index type can represent")]
    IdSpaceExhausted {
        /// Number of `<node>` elements declared in the document.
        declared: usize,
    },
    /// An `<edge>` references a node id never declared by a `<node>`.
    #[error("GraphML edge references undeclared node id: {0:?}")]
    UnknownEndpoint(String),
    /// The document declares `edgedefault="undirected"`: mirt graphs are
    /// directed, so the import is rejected (fail-closed) rather than
    /// silently inventing an orientation.
    #[error("undirected GraphML is not supported (mirt graphs are directed)")]
    UndirectedGraph,
    /// An imported link violates the graph's constraints — the import is
    /// rejected (fail-closed).
    #[error("imported link rejected: {0}")]
    InvalidLink(#[from] LinkError<Ix>),
    /// The payload built by `make_payload` violates the insertion contract
    /// (id different from the internal id, or pre-filled adjacency) — the
    /// import is rejected (fail-closed).
    #[error("invalid node payload: {0}")]
    InvalidPayload(#[source] crate::validation::ValidationError<Ix>),
}

/// Parsed GraphML document: nodes in declaration order (original string id
/// + label) and edges as original string id pairs.
#[cfg(feature = "graphml")]
struct GraphMlDoc {
    nodes: Vec<(String, String)>,
    edges: Vec<(String, String)>,
}

/// Convert a sequential internal index to `Ix`, rejecting indexes that do
/// not survive the `from_usize`/`to_usize` round-trip: `from_usize`
/// **saturates**, so beyond the `Ix` range the same id would be produced
/// twice and `Graph::add_node` would silently replace the earlier node
/// (fail-closed instead: [`GraphMlError::IdSpaceExhausted`]).
#[cfg(feature = "graphml")]
fn seq_index_to_ix<Ix: IndexType>(index: usize, declared: usize) -> Result<Ix, GraphMlError<Ix>> {
    let ix = Ix::from_usize(index);
    if ix.to_usize() != index {
        return Err(GraphMlError::IdSpaceExhausted { declared });
    }
    Ok(ix)
}

/// Parse a GraphML document with quick-xml (event-based, no serde).
///
/// Tolerant reading: unknown elements/attributes are ignored, element
/// names are matched on their local name (namespace prefixes accepted),
/// `<data key="label">` carries the node label (other keys ignored), and
/// edges may appear before their nodes. Only `edgedefault="directed"`
/// (whitespace-trimmed, checked on both `<graph>` and `<graph/>` forms; or
/// absent) is accepted — `undirected` (any case) is rejected with
/// [`GraphMlError::UndirectedGraph`], any other value with
/// [`GraphMlError::Xml`]. `<node>` elements must not nest: a nested `<node>`
/// is rejected with [`GraphMlError::Xml`] instead of silently dropping the
/// outer node.
#[cfg(feature = "graphml")]
fn parse_graphml<Ix: IndexType>(xml: &str) -> Result<GraphMlDoc, GraphMlError<Ix>> {
    use quick_xml::events::Event;

    let mut reader = quick_xml::Reader::from_str(xml);
    // Keep text as-is: entities arrive as separate `GeneralRef` events
    // and trimming here would eat spaces around them. Labels are trimmed
    // when the node is finalized instead.
    reader.config_mut().trim_text(false);

    let mut nodes: Vec<(String, String)> = Vec::new();
    let mut edges: Vec<(String, String)> = Vec::new();
    let mut seen_ids: std::collections::HashSet<String> = std::collections::HashSet::new();

    // Current node being read: (original id, label under construction).
    let mut current_node: Option<(String, String)> = None;
    // Whether we are inside a `<data key="label">` element.
    let mut in_label = false;

    /// Read a required attribute of an element, as a decoded string.
    fn required_attr<Ix: IndexType>(
        e: &quick_xml::events::BytesStart,
        element: &'static str,
        attribute: &'static str,
    ) -> Result<String, GraphMlError<Ix>> {
        for attr in e.attributes() {
            let attr = attr.map_err(|err| GraphMlError::Xml(err.to_string()))?;
            if attr.key.local_name().as_ref() == attribute {
                return attr
                    .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                    .map(|v| v.into_owned())
                    .map_err(|err| GraphMlError::Xml(err.to_string()));
            }
        }
        Err(GraphMlError::MissingAttribute { element, attribute })
    }

    /// Read an optional attribute of an element, as a decoded string.
    fn optional_attr<Ix: IndexType>(
        e: &quick_xml::events::BytesStart,
        attribute: &str,
    ) -> Result<Option<String>, GraphMlError<Ix>> {
        for attr in e.attributes() {
            let attr = attr.map_err(|err| GraphMlError::Xml(err.to_string()))?;
            if attr.key.local_name().as_ref() == attribute {
                return attr
                    .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                    .map(|v| Some(v.into_owned()))
                    .map_err(|err| GraphMlError::Xml(err.to_string()));
            }
        }
        Ok(None)
    }

    /// Reject any `edgedefault` other than `directed` (after trimming
    /// whitespace): mirt graphs are directed, so a non-directed document
    /// must not be imported by silently inventing an orientation. Called on
    /// both `Start` and `Empty` `<graph>` events.
    fn check_edgedefault<Ix: IndexType>(
        e: &quick_xml::events::BytesStart,
    ) -> Result<(), GraphMlError<Ix>> {
        if let Some(default) = optional_attr(e, "edgedefault")? {
            let trimmed = default.trim();
            if trimmed != "directed" {
                return Err(if trimmed.eq_ignore_ascii_case("undirected") {
                    GraphMlError::UndirectedGraph
                } else {
                    GraphMlError::Xml(format!(
                        "unsupported edgedefault {default:?}: only \"directed\" is accepted"
                    ))
                });
            }
        }
        Ok(())
    }

    /// Reject a nested `<node>`: the outer node being read would otherwise be
    /// silently overwritten (and lost) when the inner one starts.
    fn check_not_nested<Ix: IndexType>(
        current_node: &Option<(String, String)>,
    ) -> Result<(), GraphMlError<Ix>> {
        if current_node.is_some() {
            return Err(GraphMlError::Xml(
                "nested <node> element: a <node> cannot contain another <node>".into(),
            ));
        }
        Ok(())
    }

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                "graph" => check_edgedefault(&e)?,
                "node" => {
                    check_not_nested(&current_node)?;
                    let id = required_attr(&e, "node", "id")?;
                    if !seen_ids.insert(id.clone()) {
                        return Err(GraphMlError::DuplicateNode(id));
                    }
                    current_node = Some((id, String::new()));
                }
                "data" => {
                    let key = optional_attr(&e, "key")?;
                    in_label = key.as_deref() == Some("label");
                }
                "edge" => {
                    // Expanded form `<edge ...></edge>`: read the endpoints
                    // right away; the matching `End` is ignored.
                    let source = required_attr(&e, "edge", "source")?;
                    let target = required_attr(&e, "edge", "target")?;
                    edges.push((source, target));
                }
                _ => {}
            },
            Ok(Event::Empty(e)) => match e.local_name().as_ref() {
                "graph" => check_edgedefault(&e)?,
                "node" => {
                    check_not_nested(&current_node)?;
                    let id = required_attr(&e, "node", "id")?;
                    if !seen_ids.insert(id.clone()) {
                        return Err(GraphMlError::DuplicateNode(id));
                    }
                    nodes.push((id, String::new()));
                }
                "edge" => {
                    let source = required_attr(&e, "edge", "source")?;
                    let target = required_attr(&e, "edge", "target")?;
                    edges.push((source, target));
                }
                _ => {}
            },
            Ok(Event::Text(e)) => {
                if in_label && let Some((_, label)) = current_node.as_mut() {
                    label.push_str(&e.xml10_content());
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if in_label && let Some((_, label)) = current_node.as_mut() {
                    // Entity references arrive as separate events in
                    // quick-xml 0.43: resolve the predefined and numeric
                    // ones; anything else (custom DTD entities) is rejected
                    // (fail-closed: no silent data loss).
                    let name = e.xml10_content();
                    let resolved: String = match name.as_ref() {
                        "amp" => "&".to_string(),
                        "lt" => "<".to_string(),
                        "gt" => ">".to_string(),
                        "quot" => "\"".to_string(),
                        "apos" => "'".to_string(),
                        _ => {
                            let code = name
                                .strip_prefix("#x")
                                .map(|h| u32::from_str_radix(h, 16))
                                .or_else(|| name.strip_prefix('#').map(|d| d.parse::<u32>()))
                                .transpose()
                                .map_err(|_| {
                                    GraphMlError::Xml(format!("invalid numeric entity: &{name};"))
                                })?;
                            match code.and_then(char::from_u32) {
                                Some(c) => c.to_string(),
                                None => {
                                    return Err(GraphMlError::Xml(format!(
                                        "unsupported entity: &{name};"
                                    )));
                                }
                            }
                        }
                    };
                    label.push_str(&resolved);
                }
            }
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                "node" => {
                    if let Some(node) = current_node.take() {
                        nodes.push(node);
                    }
                }
                "data" => in_label = false,
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(err) => return Err(GraphMlError::Xml(err.to_string())),
            _ => {}
        }
    }

    Ok(GraphMlDoc { nodes, edges })
}

#[cfg(feature = "graphml")]
impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Reads a graph from GraphML (the format written by
    /// [`Graph::to_graphml`]; also accepts standard GraphML exports from
    /// yEd, Gephi, networkx `readwrite.graphml`, …: unknown elements and
    /// attributes are ignored, namespace prefixes are accepted).
    ///
    /// GraphML node ids are **opaque strings**: they are mapped to internal
    /// [`IndexType`] ids sequentially (`0, 1, 2, …`) in declaration order.
    /// **Payload construction is delegated to `make_payload`**, called with
    /// `(internal_id, original_id, label)` for each node — `original_id` is
    /// the string id from the document, `label` the content of
    /// `<data key="label">` (defaulting to `""`). Pass e.g.
    /// `|ix, original, _label| Node::new(ix, original)` to keep the
    /// original ids as node names, or map real-data attributes to your
    /// domain payload. The constructed payload must report the internal id
    /// and carry no pre-filled adjacency ([`GraphMlError::InvalidPayload`]
    /// otherwise): links are declared by the `<edge>` elements only.
    ///
    /// Only **directed** graphs are accepted: any `edgedefault` value other
    /// than `"directed"` — whitespace-trimmed, checked on both the `<graph>`
    /// and `<graph/>` forms — is rejected, `undirected` (any case) with
    /// [`GraphMlError::UndirectedGraph`] and any other value with
    /// [`GraphMlError::Xml`] (fail-closed — mirt will not silently invent an
    /// orientation). Nested `<node>` elements are rejected with
    /// [`GraphMlError::Xml`] as well (the outer node would otherwise be
    /// silently lost). Edge weights are not carried by this reading
    /// (`E::default()`), like the node-link JSON reader.
    ///
    /// Because internal ids are assigned sequentially (`0, 1, 2, …`), a
    /// document declaring more nodes than `Ix` can represent is rejected
    /// with [`GraphMlError::IdSpaceExhausted`] — beyond that point
    /// `from_usize` would saturate and silently replace earlier nodes.
    ///
    /// **Fail-closed**: duplicate node ids, missing required attributes,
    /// edges referencing undeclared nodes, and every imported link going
    /// through [`Graph::link_weighted`] (cycles, diamonds under strict
    /// multitree constraints) are rejected with a structured error. No
    /// partial graph is ever returned. Like `link_weighted`, constraint
    /// validation is skipped under the `unchecked` feature — do not use
    /// that feature when reading untrusted input.
    ///
    /// Ref: <http://graphml.graphdrawing.org/specification.html>.
    pub fn from_graphml(
        xml: &str,
        make_payload: impl Fn(Ix, &str, &str) -> N,
    ) -> Result<Graph<C, N, E, Ix>, GraphMlError<Ix>>
    where
        N: Clone,
        E: Clone + Default,
    {
        let doc = parse_graphml(xml)?;
        let mut g: Graph<C, N, E, Ix> = Graph::new();
        // Borrowed keys: the document outlives the map, no per-node String clone.
        let mut id_map: std::collections::HashMap<&str, Ix> = std::collections::HashMap::new();
        for (index, (original_id, label)) in doc.nodes.iter().enumerate() {
            // Round-trip check: guarantees `ix` is fresh (sequential ids that
            // saturate would collide and `add_node` would silently replace).
            let ix = seq_index_to_ix(index, doc.nodes.len())?;
            id_map.insert(original_id.as_str(), ix);
            let payload = make_payload(ix, original_id, label);
            crate::validation::check_fresh_payload(ix, &payload)
                .map_err(GraphMlError::InvalidPayload)?;
            g.add_node(payload);
        }
        for (source, target) in &doc.edges {
            let Some(&s) = id_map.get(source.as_str()) else {
                return Err(GraphMlError::UnknownEndpoint(source.clone()));
            };
            let Some(&t) = id_map.get(target.as_str()) else {
                return Err(GraphMlError::UnknownEndpoint(target.clone()));
            };
            g.link_weighted(s, t, E::default())
                .map_err(GraphMlError::InvalidLink)?;
        }
        Ok(g)
    }
}

// --- auto-dispatched readers: classify the structure, build under the ---
// --- loosest constraints that accept it (issue #7, "detect" part)   ---

/// Result of an auto-dispatched import: the imported structure is
/// classified first ([`ConstraintClass`]), then built under the
/// **loosest constraint set that accepts it**:
///
/// - [`ConstraintClass::Multitree`] → a `Graph<Multitree>` (strict
///   invariants guaranteed) ;
/// - [`ConstraintClass::Dag`] → a `Graph<Dag>` (acyclic, diamonds
///   allowed) ;
/// - [`ConstraintClass::Cyclic`] → **no graph is built**: directed cycles
///   are outside mirt's perimeter by design. The witness cycle is returned
///   so the caller can route the data to a general graph library (e.g.
///   petgraph) — the "dispatch" half of issue #7.
///
/// `#[non_exhaustive]`: new variants may be added in minor releases
/// (P1 API contract, plan note 111).
#[non_exhaustive]
pub enum AutoImport<N, E, Ix: IndexType = i64> {
    /// Structure satisfies the strict multitree invariants (no cycle, no
    /// diamond): built under [`crate::constraints::Multitree`] constraints.
    Multitree(Graph<crate::constraints::Multitree, N, E, Ix>),
    /// Acyclic structure with at least one diamond: built under [`crate::constraints::Dag`]
    /// constraints.
    Dag(Graph<crate::constraints::Dag, N, E, Ix>),
    /// Structure contains a directed cycle: no mirt graph is built.
    /// `cycle` is a witness in link order (`cycle[i] -> cycle[i+1]`, and
    /// `cycle[last] -> cycle[0]`).
    ///
    /// For the GraphML reader, ids are the sequential internal ids in
    /// node declaration order (endpoints undeclared in the document get
    /// fresh ids beyond the declared ones).
    Cyclic {
        /// Witness cycle, in link order.
        cycle: Vec<Ix>,
    },
}

impl<N, E, Ix: IndexType> std::fmt::Debug for AutoImport<N, E, Ix> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Deliberately light: no NodeData/Debug bounds on the payload.
        match self {
            AutoImport::Multitree(_) => f.write_str("AutoImport::Multitree(..)"),
            AutoImport::Dag(_) => f.write_str("AutoImport::Dag(..)"),
            AutoImport::Cyclic { cycle } => f
                .debug_struct("AutoImport::Cyclic")
                .field("cycle", cycle)
                .finish(),
        }
    }
}

/// Auto-dispatched node-link JSON import: classifies the structure, then
/// builds the graph under the loosest constraints that accept it (see
/// [`AutoImport`]).
///
/// The document is parsed twice (once for classification, once by the
/// selected reader) — import-path cost, not a hot path. All the selected
/// reader's guarantees apply on **every** path, including the cyclic one
/// (MAJOR fix 2026-12-29: the cyclic branch previously returned its witness
/// without calling the reader, so duplicate ids, undeclared endpoints,
/// self-loops, duplicate links and invalid payloads could escape rejection).
/// Concretely, before classification: file ids are range-checked
/// ([`NodeLinkError::IdOutOfRange`]), duplicate node ids are rejected
/// ([`NodeLinkError::DuplicateNode`]), and links referencing undeclared
/// endpoints, self-loops and duplicate links are rejected
/// ([`NodeLinkError::InvalidLink`]) — the reader's constraint-independent
/// guarantees. Payloads are validated by the selected reader on the graph
/// branches and explicitly on the cyclic branch before the witness is
/// returned ([`NodeLinkError::InvalidPayload`]); `make_payload` is called
/// exactly once per node on every path.
///
/// Like the underlying reader, constraint validation is skipped under the
/// `unchecked` feature — do not use that feature on untrusted input.
#[cfg(feature = "node-link-json")]
pub fn auto_from_node_link_json<N, E, Ix: IndexType>(
    json: &str,
    make_payload: impl Fn(Ix, &str) -> N,
) -> Result<AutoImport<N, E, Ix>, NodeLinkError<Ix>>
where
    N: NodeData<Ix> + Clone,
    E: Clone + Default,
{
    let doc: NodeLinkDoc = serde_json::from_str(json)?;
    // Ids are range-checked and duplicate node ids rejected upfront (same
    // guarantee as the readers and `routed_from_node_link_json`, on every
    // path including the cyclic one).
    let mut seen: std::collections::HashSet<Ix> = std::collections::HashSet::new();
    let nodes: Vec<Ix> = doc
        .nodes
        .iter()
        .map(|n| -> Result<Ix, NodeLinkError<Ix>> {
            let id = file_id_to_ix(n.id)?;
            if !seen.insert(id) {
                return Err(NodeLinkError::DuplicateNode(id));
            }
            Ok(id)
        })
        .collect::<Result<_, _>>()?;
    // Links: range-checked, then the reader's constraint-independent link
    // guarantees mirrored upfront — undeclared endpoints, self-loops and
    // duplicate links are rejected before classification (previously they
    // could escape on the cyclic branch, which never calls the reader).
    let mut link_set: std::collections::HashSet<(Ix, Ix)> = std::collections::HashSet::new();
    let links: Vec<(Ix, Ix)> = doc
        .links
        .iter()
        .map(|l| -> Result<(Ix, Ix), NodeLinkError<Ix>> {
            let source = file_id_to_ix(l.source)?;
            let target = file_id_to_ix(l.target)?;
            if !seen.contains(&source) {
                return Err(NodeLinkError::InvalidLink(LinkError::NodeNotFound(source)));
            }
            if !seen.contains(&target) {
                return Err(NodeLinkError::InvalidLink(LinkError::NodeNotFound(target)));
            }
            if source == target {
                return Err(NodeLinkError::InvalidLink(LinkError::SelfLoop));
            }
            if !link_set.insert((source, target)) {
                return Err(NodeLinkError::InvalidLink(LinkError::AlreadyExists));
            }
            Ok((source, target))
        })
        .collect::<Result<Vec<_>, NodeLinkError<Ix>>>()?;
    match crate::model::classify_structure(&nodes, &links) {
        ConstraintClass::Cyclic { cycle } => {
            // The fail-closed reader is not called on this branch: validate
            // the payload contract explicitly before returning the witness
            // (same guarantee as the readers; `make_payload` is called once
            // per node here, exactly as on the graph branches).
            for (node, &id) in doc.nodes.iter().zip(nodes.iter()) {
                let label = node.label.as_deref().unwrap_or("");
                let payload = make_payload(id, label);
                crate::validation::check_fresh_payload(id, &payload)
                    .map_err(NodeLinkError::InvalidPayload)?;
            }
            Ok(AutoImport::Cyclic { cycle })
        }
        ConstraintClass::Multitree => Ok(AutoImport::Multitree(Graph::<
            crate::constraints::Multitree,
            N,
            E,
            Ix,
        >::from_node_link_json(
            json, &make_payload
        )?)),
        ConstraintClass::Dag { .. } => {
            Ok(AutoImport::Dag(
                Graph::<crate::constraints::Dag, N, E, Ix>::from_node_link_json(
                    json,
                    &make_payload,
                )?,
            ))
        }
    }
}

/// Auto-dispatched GraphML import: classifies the structure, then builds
/// the graph under the loosest constraints that accept it (see
/// [`AutoImport`]).
///
/// GraphML string ids are mapped to sequential internal ids in declaration
/// order (as in [`Graph::from_graphml`]), and the classification runs on that
/// mapped structure.
///
/// The document is parsed twice (once for classification, once by the
/// selected reader). All the selected reader's guarantees apply on **every**
/// path, including the cyclic one (MAJOR fix 2026-12-29: the cyclic branch
/// previously returned its witness without calling the reader, so undeclared
/// endpoints, self-loops, duplicate edges and invalid payloads could escape
/// rejection). `parse_graphml` already rejects malformed XML, missing
/// attributes, duplicate node ids, nested `<node>` and non-directed
/// `edgedefault`; before classification this function additionally rejects
/// edges referencing undeclared nodes ([`GraphMlError::UnknownEndpoint`]),
/// self-loops and duplicate edges ([`GraphMlError::InvalidLink`]), and the id
/// space larger than `Ix` ([`GraphMlError::IdSpaceExhausted`]). Payloads are
/// validated by the selected reader on the graph branches and explicitly on
/// the cyclic branch before the witness is returned
/// ([`GraphMlError::InvalidPayload`]); `make_payload` is called exactly once
/// per node on every path.
#[cfg(feature = "graphml")]
pub fn auto_from_graphml<N, E, Ix: IndexType>(
    xml: &str,
    make_payload: impl Fn(Ix, &str, &str) -> N,
) -> Result<AutoImport<N, E, Ix>, GraphMlError<Ix>>
where
    N: NodeData<Ix> + Clone,
    E: Clone + Default,
{
    let doc = parse_graphml::<Ix>(xml)?;
    // Map string ids to sequential internal ids (declaration order).
    // Undeclared edge endpoints are rejected upfront (reader guarantee, every
    // path including the cyclic one) instead of being added on the fly for
    // classification — previously they could escape `UnknownEndpoint` on the
    // cyclic branch, which never calls the reader.
    let mut id_map: std::collections::HashMap<String, Ix> = std::collections::HashMap::new();
    let mut nodes: Vec<Ix> = Vec::with_capacity(doc.nodes.len());
    for (original_id, _) in &doc.nodes {
        let ix = seq_index_to_ix(nodes.len(), doc.nodes.len())?;
        id_map.insert(original_id.clone(), ix);
        nodes.push(ix);
    }
    let mut link_set: std::collections::HashSet<(Ix, Ix)> = std::collections::HashSet::new();
    let mut links: Vec<(Ix, Ix)> = Vec::with_capacity(doc.edges.len());
    for (s, t) in &doc.edges {
        let Some(&s_ix) = id_map.get(s) else {
            return Err(GraphMlError::UnknownEndpoint(s.clone()));
        };
        let Some(&t_ix) = id_map.get(t) else {
            return Err(GraphMlError::UnknownEndpoint(t.clone()));
        };
        if s_ix == t_ix {
            return Err(GraphMlError::InvalidLink(LinkError::SelfLoop));
        }
        if !link_set.insert((s_ix, t_ix)) {
            return Err(GraphMlError::InvalidLink(LinkError::AlreadyExists));
        }
        links.push((s_ix, t_ix));
    }
    match crate::model::classify_structure(&nodes, &links) {
        ConstraintClass::Cyclic { cycle } => {
            // The fail-closed reader is not called on this branch: validate
            // the payload contract explicitly before returning the witness
            // (same guarantee as the readers; `make_payload` is called once
            // per node here, exactly as on the graph branches).
            for (index, (original_id, label)) in doc.nodes.iter().enumerate() {
                let ix = seq_index_to_ix(index, doc.nodes.len())?;
                let payload = make_payload(ix, original_id, label);
                crate::validation::check_fresh_payload(ix, &payload)
                    .map_err(GraphMlError::InvalidPayload)?;
            }
            Ok(AutoImport::Cyclic { cycle })
        }
        ConstraintClass::Multitree => Ok(AutoImport::Multitree(Graph::<
            crate::constraints::Multitree,
            N,
            E,
            Ix,
        >::from_graphml(
            xml, &make_payload
        )?)),
        ConstraintClass::Dag { .. } => {
            Ok(AutoImport::Dag(
                Graph::<crate::constraints::Dag, N, E, Ix>::from_graphml(xml, &make_payload)?,
            ))
        }
    }
}

// --- fully routed readers: issue #7 complete (cyclic data -> petgraph) ---

/// Result of a **fully routed** import (issue #7 complete): like
/// [`AutoImport`], but cyclic data is routed to a [`petgraph::Graph`]
/// instead of being returned as a bare witness.
///
/// Available only with the `petgraph-compat` feature (which pulls the
/// `petgraph` crate). Petgraph node indices are sequential in declaration
/// order; the mirt id lives in the payload (e.g. [`crate::model::Node`]).
///
/// `#[non_exhaustive]`: new variants may be added in minor releases
/// (P1 API contract, plan note 111).
#[cfg(feature = "petgraph-compat")]
#[non_exhaustive]
pub enum RoutedImport<N, E, Ix: IndexType = i64> {
    /// Structure satisfies the strict multitree invariants: built under
    /// [`crate::constraints::Multitree`] constraints.
    Multitree(Graph<crate::constraints::Multitree, N, E, Ix>),
    /// Acyclic structure with diamonds: built under
    /// [`crate::constraints::Dag`] constraints.
    Dag(Graph<crate::constraints::Dag, N, E, Ix>),
    /// Cyclic structure routed to petgraph (outside mirt's perimeter).
    /// Edge weights are `E::default()` (the formats do not carry weights),
    /// as in the mirt readers.
    Petgraph(petgraph::Graph<N, E>),
}

#[cfg(feature = "petgraph-compat")]
impl<N, E, Ix: IndexType> std::fmt::Debug for RoutedImport<N, E, Ix> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RoutedImport::Multitree(_) => f.write_str("RoutedImport::Multitree(..)"),
            RoutedImport::Dag(_) => f.write_str("RoutedImport::Dag(..)"),
            RoutedImport::Petgraph(g) => f
                .debug_struct("RoutedImport::Petgraph")
                .field("node_count", &g.node_count())
                .field("edge_count", &g.edge_count())
                .finish(),
        }
    }
}

/// Fully routed node-link JSON import (issue #7 complete): classifies the
/// structure, then builds under the loosest constraints that accept it —
/// `Multitree`, `Dag`, or **petgraph** for cyclic data.
///
/// Requires both the `node-link-json` and `petgraph-compat` features.
/// Duplicate node ids are rejected upfront ([`NodeLinkError::DuplicateNode`],
/// same guarantee as the readers), and file ids outside the `Ix` range are
/// rejected with [`NodeLinkError::IdOutOfRange`] on every path — including
/// the petgraph branch, where a saturated id would otherwise silently
/// collide in the payloads. Self-loops and duplicate links are rejected
/// upfront on every path too ([`NodeLinkError::InvalidLink`], MAJOR fix
/// 2026-12-29, follow-up of MR #140), and the payload contract
/// (`make_payload` must report the file id and carry no pre-filled
/// adjacency) is enforced on every path: by the reader on the graph
/// branches, explicitly on the petgraph branch
/// ([`NodeLinkError::InvalidPayload`]). In the petgraph branch, links
/// referencing undeclared endpoints remain tolerated: the endpoint node is
/// added on the fly with an empty label (the routing escape hatch,
/// documented behavior — on the graph branches the reader rejects them).
/// `make_payload` is called exactly once per node on every path.
#[cfg(all(feature = "node-link-json", feature = "petgraph-compat"))]
pub fn routed_from_node_link_json<N, E, Ix: IndexType>(
    json: &str,
    make_payload: impl Fn(Ix, &str) -> N,
) -> Result<RoutedImport<N, E, Ix>, NodeLinkError<Ix>>
where
    N: NodeData<Ix> + Clone,
    E: Clone + Default,
{
    let doc: NodeLinkDoc = serde_json::from_str(json)?;
    // Duplicate and out-of-`Ix`-range ids rejected upfront (same guarantee
    // as the readers, on every path including the petgraph branch).
    let mut seen: std::collections::HashSet<Ix> = std::collections::HashSet::new();
    for n in &doc.nodes {
        let id = file_id_to_ix(n.id)?;
        if !seen.insert(id) {
            return Err(NodeLinkError::DuplicateNode(id));
        }
    }
    let nodes: Vec<Ix> = doc
        .nodes
        .iter()
        .map(|n| file_id_to_ix(n.id))
        .collect::<Result<_, _>>()?;
    // Self-loops and duplicate links are rejected upfront on every path
    // (MAJOR fix 2026-12-29, follow-up of MR #140 which left `routed_*`
    // unchanged): previously the petgraph branch silently accepted them
    // (self-loop edge / parallel edges), while `auto_from_node_link_json`
    // rejects the same input. Undeclared endpoints remain tolerated — the
    // documented routing escape hatch, petgraph branch only (on the graph
    // branches the reader rejects them).
    let mut link_set: std::collections::HashSet<(Ix, Ix)> = std::collections::HashSet::new();
    let links: Vec<(Ix, Ix)> = doc
        .links
        .iter()
        .map(|l| -> Result<(Ix, Ix), NodeLinkError<Ix>> {
            let source = file_id_to_ix(l.source)?;
            let target = file_id_to_ix(l.target)?;
            if source == target {
                return Err(NodeLinkError::InvalidLink(LinkError::SelfLoop));
            }
            if !link_set.insert((source, target)) {
                return Err(NodeLinkError::InvalidLink(LinkError::AlreadyExists));
            }
            Ok((source, target))
        })
        .collect::<Result<Vec<_>, NodeLinkError<Ix>>>()?;
    match crate::model::classify_structure(&nodes, &links) {
        ConstraintClass::Multitree => Ok(RoutedImport::Multitree(Graph::<
            crate::constraints::Multitree,
            N,
            E,
            Ix,
        >::from_node_link_json(
            json, &make_payload
        )?)),
        ConstraintClass::Dag { .. } => {
            Ok(RoutedImport::Dag(
                Graph::<crate::constraints::Dag, N, E, Ix>::from_node_link_json(
                    json,
                    &make_payload,
                )?,
            ))
        }
        ConstraintClass::Cyclic { .. } => {
            // Route to petgraph: build directly from the parsed document.
            // The payload contract is enforced here explicitly (MAJOR fix
            // 2026-12-29, follow-up of MR #140): the fail-closed reader is
            // not called on this branch, so without this check an invalid
            // payload (id mismatch, pre-filled adjacency) was silently
            // stored. `make_payload` is still called exactly once per node.
            let mut pg: petgraph::Graph<N, E> = petgraph::Graph::new();
            let mut index: std::collections::HashMap<Ix, petgraph::graph::NodeIndex> =
                std::collections::HashMap::new();
            for n in &doc.nodes {
                let id = file_id_to_ix(n.id)?;
                let label = n.label.as_deref().unwrap_or("");
                let payload = make_payload(id, label);
                crate::validation::check_fresh_payload(id, &payload)
                    .map_err(NodeLinkError::InvalidPayload)?;
                let ni = pg.add_node(payload);
                index.insert(id, ni);
            }
            for l in &doc.links {
                let s = file_id_to_ix(l.source)?;
                let t = file_id_to_ix(l.target)?;
                // Undeclared endpoints are added on the fly (documented
                // routing escape hatch); their payloads must satisfy the
                // same contract as declared nodes.
                let ns = match index.get(&s) {
                    Some(&ni) => ni,
                    None => {
                        let payload = make_payload(s, "");
                        crate::validation::check_fresh_payload(s, &payload)
                            .map_err(NodeLinkError::InvalidPayload)?;
                        let ni = pg.add_node(payload);
                        index.insert(s, ni);
                        ni
                    }
                };
                let nt = match index.get(&t) {
                    Some(&ni) => ni,
                    None => {
                        let payload = make_payload(t, "");
                        crate::validation::check_fresh_payload(t, &payload)
                            .map_err(NodeLinkError::InvalidPayload)?;
                        let ni = pg.add_node(payload);
                        index.insert(t, ni);
                        ni
                    }
                };
                pg.add_edge(ns, nt, E::default());
            }
            Ok(RoutedImport::Petgraph(pg))
        }
    }
}

/// Fully routed GraphML import (issue #7 complete): classifies the
/// structure, then builds under the loosest constraints that accept it —
/// `Multitree`, `Dag`, or **petgraph** for cyclic data.
///
/// Requires both the `graphml` and `petgraph-compat` features. Same
/// guarantees as [`routed_from_node_link_json`]: duplicate ids rejected
/// upfront with [`GraphMlError::DuplicateNode`]; a document declaring more
/// nodes than `Ix` can represent rejected with
/// [`GraphMlError::IdSpaceExhausted`] on every path, petgraph branch
/// included; self-loops and duplicate edges rejected upfront on every path
/// ([`GraphMlError::InvalidLink`], MAJOR fix 2026-12-29, follow-up of MR
/// #140); the payload contract enforced on every path, explicitly on the
/// petgraph branch ([`GraphMlError::InvalidPayload`]); undeclared endpoints
/// added on the fly in the petgraph branch only (documented routing escape
/// hatch — on the graph branches the reader rejects them with
/// [`GraphMlError::UnknownEndpoint`]). Petgraph node indices are sequential
/// in declaration order; the original string id is passed to `make_payload`,
/// called exactly once per node on every path.
#[cfg(all(feature = "graphml", feature = "petgraph-compat"))]
pub fn routed_from_graphml<N, E, Ix: IndexType>(
    xml: &str,
    make_payload: impl Fn(Ix, &str, &str) -> N,
) -> Result<RoutedImport<N, E, Ix>, GraphMlError<Ix>>
where
    N: NodeData<Ix> + Clone,
    E: Clone + Default,
{
    let doc = parse_graphml::<Ix>(xml)?;
    // Duplicate ids rejected upfront (parse_graphml already enforces this,
    // but keep the guarantee explicit at this API level too).
    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for (original_id, _) in &doc.nodes {
        if !seen.insert(original_id.as_str()) {
            return Err(GraphMlError::DuplicateNode(original_id.clone()));
        }
    }
    // Classification mapping: string ids -> sequential internal ids.
    let mut id_map: std::collections::HashMap<String, Ix> = std::collections::HashMap::new();
    let mut nodes: Vec<Ix> = Vec::with_capacity(doc.nodes.len());
    for (original_id, _) in &doc.nodes {
        let ix = seq_index_to_ix(nodes.len(), doc.nodes.len())?;
        id_map.insert(original_id.clone(), ix);
        nodes.push(ix);
    }
    // Self-loops and duplicate edges are rejected upfront on every path
    // (MAJOR fix 2026-12-29, follow-up of MR #140 which left `routed_*`
    // unchanged): previously the petgraph branch silently accepted them,
    // while `auto_from_graphml` rejects the same input. Undeclared endpoints
    // remain tolerated — the documented routing escape hatch, petgraph
    // branch only (on the graph branches the reader rejects them with
    // `UnknownEndpoint`).
    let mut link_set: std::collections::HashSet<(Ix, Ix)> = std::collections::HashSet::new();
    let mut links: Vec<(Ix, Ix)> = Vec::with_capacity(doc.edges.len());
    for (s, t) in &doc.edges {
        let s_ix = match id_map.get(s) {
            Some(&ix) => ix,
            None => {
                let ix = seq_index_to_ix(nodes.len(), doc.nodes.len())?;
                nodes.push(ix);
                id_map.insert(s.clone(), ix);
                ix
            }
        };
        let t_ix = match id_map.get(t) {
            Some(&ix) => ix,
            None => {
                let ix = seq_index_to_ix(nodes.len(), doc.nodes.len())?;
                nodes.push(ix);
                id_map.insert(t.clone(), ix);
                ix
            }
        };
        if s_ix == t_ix {
            return Err(GraphMlError::InvalidLink(LinkError::SelfLoop));
        }
        if !link_set.insert((s_ix, t_ix)) {
            return Err(GraphMlError::InvalidLink(LinkError::AlreadyExists));
        }
        links.push((s_ix, t_ix));
    }
    match crate::model::classify_structure(&nodes, &links) {
        ConstraintClass::Multitree => Ok(RoutedImport::Multitree(Graph::<
            crate::constraints::Multitree,
            N,
            E,
            Ix,
        >::from_graphml(
            xml, &make_payload
        )?)),
        ConstraintClass::Dag { .. } => {
            Ok(RoutedImport::Dag(
                Graph::<crate::constraints::Dag, N, E, Ix>::from_graphml(xml, &make_payload)?,
            ))
        }
        ConstraintClass::Cyclic { .. } => {
            // Route to petgraph: build directly from the parsed document.
            // The payload contract is enforced here explicitly (MAJOR fix
            // 2026-12-29, follow-up of MR #140): the fail-closed reader is
            // not called on this branch, so without this check an invalid
            // payload (id mismatch, pre-filled adjacency) was silently
            // stored. `make_payload` is still called exactly once per node.
            let mut pg: petgraph::Graph<N, E> = petgraph::Graph::new();
            let mut index: std::collections::HashMap<String, petgraph::graph::NodeIndex> =
                std::collections::HashMap::new();
            let mut next_ix = 0usize;
            for (original_id, label) in &doc.nodes {
                let ix = seq_index_to_ix(next_ix, doc.nodes.len())?;
                next_ix += 1;
                let payload = make_payload(ix, original_id, label);
                crate::validation::check_fresh_payload(ix, &payload)
                    .map_err(GraphMlError::InvalidPayload)?;
                let ni = pg.add_node(payload);
                index.insert(original_id.clone(), ni);
            }
            for (s, t) in &doc.edges {
                // Undeclared endpoints are added on the fly (documented
                // routing escape hatch); their payloads must satisfy the
                // same contract as declared nodes.
                let ns = match index.get(s) {
                    Some(&ni) => ni,
                    None => {
                        let ix = seq_index_to_ix(next_ix, doc.nodes.len())?;
                        next_ix += 1;
                        let payload = make_payload(ix, s, "");
                        crate::validation::check_fresh_payload(ix, &payload)
                            .map_err(GraphMlError::InvalidPayload)?;
                        let ni = pg.add_node(payload);
                        index.insert(s.clone(), ni);
                        ni
                    }
                };
                let nt = match index.get(t) {
                    Some(&ni) => ni,
                    None => {
                        let ix = seq_index_to_ix(next_ix, doc.nodes.len())?;
                        next_ix += 1;
                        let payload = make_payload(ix, t, "");
                        crate::validation::check_fresh_payload(ix, &payload)
                            .map_err(GraphMlError::InvalidPayload)?;
                        let ni = pg.add_node(payload);
                        index.insert(t.clone(), ni);
                        ni
                    }
                };
                pg.add_edge(ns, nt, E::default());
            }
            Ok(RoutedImport::Petgraph(pg))
        }
    }
}
