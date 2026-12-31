//! Sérialisation et export de `Graph` : format wire serde v2, impls
//! `Serialize`/`Deserialize`, exporters DOT/GraphML/node-link JSON et
//! adaptateurs d'échappement. Déplacé depuis `model/mod.rs` — chantier A4
//! lot 6 (note vault 127).

use std::collections::HashMap;
use std::fmt;

use super::{Graph, NodeData};
use crate::constraints::{Constraints, GlobalConstraints};
use crate::index::IndexType;
use crate::validation::ValidationError;

/// One link record of the serde v2 wire format: `{ "origin", "dest",
/// "weight" }`.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(bound(
    serialize = "E: serde::Serialize, Ix: serde::Serialize",
    deserialize = "E: serde::Deserialize<'de>, Ix: serde::Deserialize<'de>"
))]
struct LinkRecord<E, Ix> {
    /// Link origin.
    origin: Ix,
    /// Link destination.
    dest: Ix,
    /// Edge weight (carried by the link, so no separate weight table).
    weight: E,
}

/// Strict deserialization of the `nodes` wire map.
///
/// The derived `HashMap` deserialization silently keeps the LAST payload
/// when a key appears several times, so `try_add_node` would never see the
/// duplicate and the documented « duplicate id refused » contract was
/// violated (MAJOR fix 2026-12-31, maintainer review). This visitor sees
/// every occurrence and refuses a duplicate id immediately with
/// [`ValidationError::DuplicateId`], before any reconstruction. The wire
/// format is unchanged (still a JSON object id -> payload); the `links`
/// sequence needs no such guard because `link_weighted` already refuses
/// duplicate links (`LinkError::AlreadyExists`).
fn de_nodes_strict<'de, D, N, Ix>(deserializer: D) -> Result<HashMap<Ix, N>, D::Error>
where
    D: serde::Deserializer<'de>,
    N: serde::Deserialize<'de>,
    Ix: IndexType + serde::Deserialize<'de>,
{
    struct StrictNodes<N, Ix>(std::marker::PhantomData<fn() -> (N, Ix)>);

    impl<'de, N, Ix> serde::de::Visitor<'de> for StrictNodes<N, Ix>
    where
        N: serde::Deserialize<'de>,
        Ix: IndexType + serde::Deserialize<'de>,
    {
        type Value = HashMap<Ix, N>;

        fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
            formatter.write_str("a map of node id to payload without duplicate ids")
        }

        fn visit_map<A>(self, mut access: A) -> Result<Self::Value, A::Error>
        where
            A: serde::de::MapAccess<'de>,
        {
            let mut nodes = HashMap::with_capacity(access.size_hint().unwrap_or(0));
            while let Some((key, payload)) = access.next_entry::<Ix, N>()? {
                if nodes.contains_key(&key) {
                    return Err(serde::de::Error::custom(ValidationError::DuplicateId(key)));
                }
                nodes.insert(key, payload);
            }
            Ok(nodes)
        }
    }

    deserializer.deserialize_map(StrictNodes(std::marker::PhantomData))
}

/// Serde v2 wire format of [`Graph`] (chantier A2, note 126): `nodes` is a
/// map id -> payload (no adjacency in the payload) sorted by id, and `links`
/// is a sequence of `{ origin, dest, weight }` records sorted by
/// `(origin, dest)` — deterministic output (note 126 #5). The incremental
/// closure (`desc`/`anc`/`closure_valid`) is not serialized — it stays
/// dormant after an import until an explicit [`Graph::try_rebuild_closure`].
/// `Serialize` is fail-closed too: a link without a weight entry (incoherent
/// graph) fails the serialization instead of being silently dropped.
#[derive(serde::Deserialize)]
#[serde(bound(
    deserialize = "N: serde::Deserialize<'de>, E: serde::Deserialize<'de>, Ix: crate::index::IndexType + serde::Deserialize<'de>"
))]
struct GraphWire<N, E, Ix> {
    /// Node payloads keyed by id (adjacency excluded). Deserialized
    /// strictly via [`de_nodes_strict`]: a duplicate id is refused
    /// immediately instead of being silently overwritten.
    #[serde(deserialize_with = "de_nodes_strict")]
    nodes: HashMap<Ix, N>,
    /// Link records with their weights.
    links: Vec<LinkRecord<E, Ix>>,
}

/// Borrowed view serialized in place of [`GraphWire`] (no clone of payloads
/// or weights).
#[derive(serde::Serialize)]
#[serde(bound(
    serialize = "N: serde::Serialize, E: serde::Serialize, Ix: crate::index::IndexType + serde::Serialize"
))]
struct GraphWireRef<'a, N, E, Ix> {
    /// Node payloads keyed by id (adjacency excluded), sorted by id.
    nodes: std::collections::BTreeMap<Ix, &'a N>,
    /// Link records with borrowed weights, sorted by `(origin, dest)`.
    links: Vec<LinkRecord<&'a E, Ix>>,
}

/// Manual `Serialize` (serde v2, chantier A2): nodes map sorted by id +
/// links sorted by `(origin, dest)` — deterministic output (note 126 #5).
/// **Fail-closed**: a link without a weight entry (incoherent graph, only
/// constructible through the low-level bypasses) fails the whole
/// serialization with [`ValidationError::MissingWeight`] instead of silently
/// dropping the link.
impl<
    C: Constraints,
    N: NodeData<Ix> + serde::Serialize,
    E: serde::Serialize,
    Ix: IndexType + serde::Serialize,
> serde::Serialize for Graph<C, N, E, Ix>
{
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // Links come from the adjacency (the link source of truth), each with
        // its weight entry.
        let mut links: Vec<LinkRecord<&E, Ix>> = Vec::new();
        for &id in self.nodes.keys() {
            for &c in self.children(id) {
                let Some(w) = self.weights.get(&(id, c)) else {
                    return Err(serde::ser::Error::custom(
                        ValidationError::<Ix>::MissingWeight { from: id, to: c },
                    ));
                };
                links.push(LinkRecord {
                    origin: id,
                    dest: c,
                    weight: w,
                });
            }
        }
        links.sort_unstable_by_key(|l| (l.origin, l.dest));
        // Nodes sorted by id (BTreeMap): a plain HashMap iterates in random
        // order, which would make the output non-deterministic.
        let nodes: std::collections::BTreeMap<Ix, &N> =
            self.nodes.iter().map(|(id, n)| (*id, n)).collect();
        GraphWireRef { nodes, links }.serialize(serializer)
    }
}

/// Rebuild a graph from the serde v2 wire format through the validated
/// per-node and per-link paths. Shared by `Deserialize` and
/// [`Graph::deserialize_validated`] so both paths have exactly the same wire
/// and reconstruction semantics.
fn deserialize_graph<'de, C, N, E, Ix, D>(deserializer: D) -> Result<Graph<C, N, E, Ix>, D::Error>
where
    C: Constraints,
    N: NodeData<Ix> + Clone + serde::Deserialize<'de>,
    E: Clone + serde::Deserialize<'de>,
    Ix: IndexType + serde::Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    let wire = <GraphWire<N, E, Ix> as serde::Deserialize>::deserialize(deserializer)?;
    let mut g = Graph::<C, N, E, Ix>::new();
    for (key, payload) in wire.nodes {
        if payload.id() != key {
            return Err(serde::de::Error::custom(ValidationError::NodeIdMismatch {
                key,
                id: payload.id(),
            }));
        }
        g.try_add_node(payload).map_err(serde::de::Error::custom)?;
    }
    for link in wire.links {
        g.link_weighted(link.origin, link.dest, link.weight)
            .map_err(serde::de::Error::custom)?;
    }
    Ok(g)
}

impl<C, N, E, Ix> Graph<C, N, E, Ix>
where
    C: GlobalConstraints,
    N: NodeData<Ix>,
    Ix: IndexType,
{
    /// Deserialize a graph and validate the whole graph before returning it.
    ///
    /// This is the fail-closed counterpart of [`serde::Deserialize`] for
    /// constraint sets implementing [`GlobalConstraints`]. It first performs
    /// the same wire reconstruction as `Deserialize` (`try_add_node` +
    /// `link_weighted`), then calls [`Graph::validate_global`], which runs the
    /// structural checks and the constraint set's [`GlobalConstraints::check_global`]
    /// rule. Arbitrary custom whole-graph rules are therefore enforced here,
    /// while the incremental closure stays dormant.
    ///
    /// # Errors
    ///
    /// Returns the deserializer's error when the wire format, per-node or
    /// per-link reconstruction, structural validation, or a custom global
    /// constraint fails. Validation failures are converted with
    /// [`serde::de::Error::custom`].
    pub fn deserialize_validated<'de, D>(deserializer: D) -> Result<Self, D::Error>
    where
        N: Clone + serde::Deserialize<'de>,
        E: Clone + serde::Deserialize<'de>,
        Ix: serde::Deserialize<'de>,
        D: serde::Deserializer<'de>,
    {
        let graph: Self = deserialize_graph(deserializer)?;
        graph.validate_global().map_err(serde::de::Error::custom)?;
        Ok(graph)
    }
}

/// Manual `Deserialize` (serde v2, chantier A2) — **fail-closed** for the
/// per-node and per-link reconstruction: the graph is rebuilt through the
/// validated paths (`try_add_node` + `link_weighted`), and the `parents` lists
/// are derived from the `children` by `link_weighted`. Any incoherent input
/// (payload id ≠ map key, duplicate id — refused at the wire level by
/// `de_nodes_strict` before reconstruction —, link to an unknown id,
/// duplicate link, cycle, diamond under `Multitree`, …) is refused with a
/// structured error; the closure stays dormant.
///
/// This implementation deliberately keeps only the `C: Constraints` bound for
/// backward compatibility. It does **not** call `GlobalConstraints::check_global`:
/// use [`Graph::deserialize_validated`] when `C: GlobalConstraints`, or call
/// [`Graph::validate_global`] explicitly after deserialization, when arbitrary
/// custom whole-graph rules must also be enforced.
impl<'de, C, N, E, Ix> serde::Deserialize<'de> for Graph<C, N, E, Ix>
where
    C: Constraints,
    N: NodeData<Ix> + Clone + serde::Deserialize<'de>,
    E: Clone + serde::Deserialize<'de>,
    Ix: IndexType + serde::Deserialize<'de>,
{
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserialize_graph(deserializer)
    }
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Export the graph in DOT format (Graphviz). Node labels use the
    /// payload's `Debug` representation. Edge weights (if `E: Debug`) are
    /// included as edge labels.
    ///
    /// The output can be rendered with `dot -Tsvg graph.dot -o graph.svg`.
    /// O(V + E).
    ///
    /// **Payload requirement**: the `Debug` implementation must escape double
    /// quotes and backslashes (satisfied by `derive(Debug)` and the default
    /// [`crate::model::Node`] payload) — labels are embedded in DOT double-quoted strings,
    /// and DOT un-escapes `\"`. A custom payload whose `Debug` does not
    /// escape quotes could break out of the string; this is the caller's
    /// responsibility (code-scanning alert #5 dismissed as false positive
    /// for the default payload).
    #[must_use]
    pub fn to_dot(&self) -> String
    where
        N: fmt::Debug,
        E: fmt::Debug,
    {
        use std::fmt::Write as _;

        // Deterministic output: sort by id (`nodes` is a HashMap). The
        // sorted (id, node) pairs are reused for both passes, avoiding one
        // HashMap lookup per node per pass.
        let mut nodes: Vec<(&Ix, &N)> = self.nodes.iter().collect();
        nodes.sort_unstable_by_key(|entry| entry.0);
        let edge_count: usize = self.nodes.keys().map(|&id| self.children(id).len()).sum();
        let mut out = String::with_capacity(64 + nodes.len() * 48 + edge_count * 40);
        out.push_str("digraph {\n  rankdir=TB;\n  node [shape=box];\n");
        // Nodes
        for (id, node) in nodes.iter() {
            out.push_str("  \"");
            write!(out, "{}", id).ok();
            out.push_str("\" [label=\"");
            write!(out, "{:?}", node).ok();
            out.push_str("\"];\n");
        }
        // Edges
        for (id, _node) in nodes.iter() {
            for &child in self.children(**id) {
                out.push_str("  \"");
                write!(out, "{}", id).ok();
                out.push_str("\" -> \"");
                write!(out, "{}", child).ok();
                out.push('"');
                if let Some(w) = self.weights.get(&(**id, child)) {
                    out.push_str(" [label=\"");
                    write!(out, "{:?}", w).ok();
                    out.push_str("\"]");
                }
                out.push_str(";\n");
            }
        }
        out.push_str("}\n");
        out
    }

    /// Export the graph in GraphML format (XML-based graph exchange standard).
    /// Node labels use the payload's `Debug` representation, XML-escaped.
    ///
    /// GraphML is supported by Gephi, yEd, Cytoscape, and many graph tools.
    /// O(V + E).
    ///
    /// Labels and ids are XML-escaped (`&`, `<`, `>` in content, plus `"` in
    /// attribute values): a payload whose `Debug` output contains XML markup
    /// cannot inject elements into the export (code-scanning alert #4).
    #[must_use]
    pub fn to_graphml(&self) -> String
    where
        N: fmt::Debug,
    {
        use std::fmt::Write as _;

        // Deterministic output: sort by id (`nodes` is a HashMap); the
        // sorted (id, node) pairs are reused for both passes.
        let mut nodes: Vec<(&Ix, &N)> = self.nodes.iter().collect();
        nodes.sort_unstable_by_key(|entry| entry.0);
        let edge_count: usize = self.nodes.keys().map(|&id| self.children(id).len()).sum();
        let mut out = String::with_capacity(128 + nodes.len() * 72 + edge_count * 40);
        out.push_str(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <graphml xmlns=\"http://graphml.graphdrawing.org/xmlns\">\n\
             \x20 <graph id=\"G\" edgedefault=\"directed\">\n",
        );
        for (id, node) in nodes.iter() {
            out.push_str("    <node id=\"");
            write!(XmlAttrEsc(&mut out), "{}", id).ok();
            out.push_str("\">\n      <data key=\"label\">");
            write!(XmlContentEsc(&mut out), "{:?}", node).ok();
            out.push_str("</data>\n    </node>\n");
        }
        for (id, _node) in nodes.iter() {
            for &child in self.children(**id) {
                out.push_str("    <edge source=\"");
                write!(XmlAttrEsc(&mut out), "{}", id).ok();
                out.push_str("\" target=\"");
                write!(XmlAttrEsc(&mut out), "{}", child).ok();
                out.push_str("\"/>\n");
            }
        }
        out.push_str("  </graph>\n</graphml>\n");
        out
    }

    /// Export the graph in node-link JSON format (D3.js / networkx style).
    /// Returns a JSON string with `nodes` and `links` arrays.
    /// Node labels use the payload's `Debug` representation.
    ///
    /// Format: `{"nodes": [{"id": 1, "label": "..."}, ...], "links": [{"source": 1, "target": 2}, ...]}`
    ///
    /// JSON is generated manually to avoid adding a serialization dependency.
    /// String bodies are escaped on the fly (`"`, `\`, and control chars),
    /// so the output is valid JSON even for a custom `Debug` impl that emits
    /// raw control characters. O(V + E).
    #[must_use]
    pub fn to_node_link_json(&self) -> String
    where
        N: fmt::Debug,
    {
        use std::fmt::Write as _;

        // Deterministic output: sort by id (`nodes` is a HashMap); the
        // sorted (id, node) pairs are reused for both passes.
        let mut nodes: Vec<(&Ix, &N)> = self.nodes.iter().collect();
        nodes.sort_unstable_by_key(|entry| entry.0);
        let edge_count: usize = self.nodes.keys().map(|&id| self.children(id).len()).sum();
        let mut out = String::with_capacity(32 + nodes.len() * 56 + edge_count * 28);

        out.push_str("{\"nodes\":[");
        for (i, (id, node)) in nodes.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str("{\"id\":");
            write!(out, "{}", id).ok();
            out.push_str(",\"label\":\"");
            write!(JsonStrEsc(&mut out), "{:?}", node).ok();
            out.push_str("\"}");
        }
        out.push_str("],\"links\":[");
        let mut first = true;
        for (id, _node) in nodes.iter() {
            for &child in self.children(**id) {
                if !first {
                    out.push(',');
                }
                first = false;
                out.push_str("{\"source\":");
                write!(out, "{}", id).ok();
                out.push_str(",\"target\":");
                write!(out, "{}", child).ok();
                out.push('}');
            }
        }
        out.push_str("]}");
        out
    }
}

/// `fmt::Write` adapter appending to the inner `String` with XML **content**
/// escaping (`&`, `<`, `>`), char by char — same output as a chained
/// `replace`, without the intermediate `String` allocation.
pub(super) struct XmlContentEsc<'a>(pub(super) &'a mut String);

impl fmt::Write for XmlContentEsc<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let out = &mut self.0;
        for c in s.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                c => out.push(c),
            }
        }
        Ok(())
    }
}

/// `fmt::Write` adapter for XML **attribute** values: content escapes plus
/// `"` → `&quot;` (attributes are double-quoted in the GraphML export).
pub(super) struct XmlAttrEsc<'a>(pub(super) &'a mut String);

impl fmt::Write for XmlAttrEsc<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let out = &mut self.0;
        for c in s.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                c => out.push(c),
            }
        }
        Ok(())
    }
}

/// `fmt::Write` adapter appending to the inner `String` with JSON string-body
/// escaping: `"`, `\`, and control chars < U+0020 (`\n`, `\r`, `\t`, else
/// `\u00XX`). A raw `write!(JsonStrEsc(&mut out), "{:?}", payload)` therefore
/// always produces valid JSON — even for a custom `Debug` impl that emits raw
/// control characters, which the previous chained `replace` (only `"` and
/// `\`) let through.
pub(super) struct JsonStrEsc<'a>(pub(super) &'a mut String);

impl fmt::Write for JsonStrEsc<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let out = &mut self.0;
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => {
                    const HEX: &[u8; 16] = b"0123456789abcdef";
                    let n = c as u32;
                    out.push_str("\\u00");
                    out.push(char::from(HEX[((n >> 4) & 0xF) as usize]));
                    out.push(char::from(HEX[(n & 0xF) as usize]));
                }
                c => out.push(c),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod lot_c_tests {
    //! Regression tests for code-scanning audit lot C (alerts #4, #6).
    use super::super::*;
    use super::*;
    use crate::constraints::Dag;

    /// Alert #4: a payload whose Debug output contains XML markup must not
    /// inject elements into the GraphML export.
    #[test]
    fn to_graphml_escapes_xml_entities() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "\"><script>alert(1)</script>&"));
        g.add_node(Node::new(2, "plain"));
        g.link(1, 2).unwrap();

        let xml = g.to_graphml();
        assert!(xml.contains("&lt;script&gt;"), "xml: {xml}");
        assert!(xml.contains("&amp;"), "xml: {xml}");
        assert!(!xml.contains("<script>"), "xml: {xml}");
        assert!(!xml.contains("</script>"), "xml: {xml}");
        // the plain node and the edge are still exported
        assert!(xml.contains("<node id=\"2\">"));
        assert!(xml.contains("<edge source=\"1\" target=\"2\"/>"));
    }

    /// Direct coverage of every escaping arm of the `fmt::Write` adapters used
    /// by `to_graphml` / `to_node_link_json` (the GraphML export only feeds
    /// integer ids to `XmlAttrEsc`, so its special-char arms are not
    /// reachable through the public API — `IndexType` is not sealed, a custom
    /// `Display` could emit them).
    #[test]
    fn escape_adapters_cover_all_arms() {
        use std::fmt::Write as _;

        let mut s = String::new();
        write!(XmlContentEsc(&mut s), "a&b<c>d\"e").unwrap();
        assert_eq!(s, "a&amp;b&lt;c&gt;d\"e");

        let mut s = String::new();
        write!(XmlAttrEsc(&mut s), "a&b<c>d\"e").unwrap();
        assert_eq!(s, "a&amp;b&lt;c&gt;d&quot;e");

        let mut s = String::new();
        write!(
            JsonStrEsc(&mut s),
            "q\" bs\\ nl\n cr\r tab\t u01\u{1} u1f\u{1f} end"
        )
        .unwrap();
        assert_eq!(
            s,
            "q\\\" bs\\\\ nl\\n cr\\r tab\\t u01\\u0001 u1f\\u001f end"
        );
    }

    /// Alert #6: on a general DAG, a transitive edge must be dropped while
    /// essential edges are kept (reachability-based reduction).
    #[test]
    fn transitive_reduction_drops_transitive_edge_on_dag() {
        let mut g: Graph<Dag> = Graph::new();
        for id in 1..=4 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        g.link(2, 4).unwrap();
        g.link(3, 4).unwrap();
        g.link(1, 4).unwrap(); // transitive: 1->2->4 and 1->3->4 exist

        let tr = g.transitive_reduction();
        assert!(!tr.has_child(1, 4), "transitive edge must be dropped");
        assert!(tr.has_child(1, 2));
        assert!(tr.has_child(1, 3));
        assert!(tr.has_child(2, 4));
        assert!(tr.has_child(3, 4));
    }

    /// Alert #6: stacked skip-edges make the number of paths between two
    /// nodes exponential (Fibonacci). The old path-enumerating reduction
    /// materialized all of them; the reachability-based one stays polynomial.
    /// Chain v0..v30 with edges i->i+1 and i->i+2: exactly F(31) = 1 346 269
    /// paths from v0 to v30 (paths follow the Fibonacci recurrence
    /// p(n) = p(n-1) + p(n-2), so p(n) = F(n+1); the previous "~F(30) ~ 832k"
    /// was off by one index — F(30) = 832 040). Oracle test:
    /// `count_paths_skip_chain_matches_fibonacci_oracle` in tests/oracles.rs.
    /// The old code would take seconds to minutes here.
    #[test]
    fn transitive_reduction_exponential_paths_terminates() {
        const N: i64 = 30;
        let mut g: Graph<Dag> = Graph::new();
        for id in 0..=N {
            g.add_node(Node::new(id, format!("v{id}")));
        }
        for i in 0..N {
            g.link(i, i + 1).unwrap();
            if i + 2 <= N {
                g.link(i, i + 2).unwrap();
            }
        }

        let tr = g.transitive_reduction();
        // skip-edges are transitive (i->i+1->i+2), chain edges are essential
        assert!(tr.has_child(0, 1));
        assert!(!tr.has_child(0, 2), "skip edge must be dropped");
        assert!(tr.has_child(N - 1, N));
        assert!(!tr.has_child(N - 2, N));
        // node set preserved
        assert_eq!(tr.all_ids().len(), (N + 1) as usize);
    }
}
