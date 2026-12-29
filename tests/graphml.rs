//! Integration tests for the GraphML reader (issue #42, phase 5).

#![cfg(all(feature = "graphml", not(feature = "unchecked")))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::GraphMlError;
use mirt_core::constraints::Multitree;
use mirt_core::model::{Graph, LinkError, Node};

fn node(id: i64, name: &str) -> Node {
    Node::new(id, name)
}

/// Payloa constructor keeping the original GraphML string id as name.
fn node_from_graphml(id: i64, original: &str, _label: &str) -> Node {
    Node::new(id, original)
}

/// Structural round-trip: ids and links survive `to_graphml` =
/// `from_graphml` (labels are Debug strings — lossy by design).
#[test]
fn graphml_structural_round_trip() {
    let mut g: Graph = Graph::new();
    for (id, name) in [(1, "a"), (2, "b"), (3, "c"), (4, "d")] {
        g.add_node(node(id, name));
    }
    g.link(1, 2).unwrap();
    g.link(1, 3).unwrap();
    g.link(2, 4).unwrap();
    g.link(3, 4).unwrap_err(); // diamond rejected in strict multitree

    let xml = g.to_graphml();
    let back: Graph = Graph::from_graphml(&xml, node_from_graphml).expect("round-trip read");
    assert_eq!(back.all_ids().len(), g.all_ids().len());
    assert_eq!(back.weights().len(), g.weights().len());
    // internal ids are re-assigned sequentially in declaration order
    // (to_graphml writes nodes sorted by id: 1,2,3,4 -> 0,1,2,3)
    for (old, new) in [(1, 0), (2, 1), (3, 2), (4, 3)] {
        assert_eq!(back.get(new).unwrap().name, old.to_string());
    }
    assert!(back.has_child(0, 1));
    assert!(back.has_child(0, 2));
    assert!(back.has_child(1, 3));
}

/// Standard GraphML from real-world tools: string ids, namespace
/// prefixes, extra elements/attributes ignored, edges before nodes,
/// self-closing and expanded edge forms.
#[test]
fn graphml_accepts_real_world_dialects() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<graphml xmlns="http://graphml.graphdrawing.org/xmlns"
         xmlns:y="http://www.yworks.com/xml/graphml">
  <key id="d0" for="node" attr.name="label" attr.type="string"/>
  <graph id="G" edgedefault="directed">
    <edge source="n1" target="n2"/>
    <node id="n0">
      <data key="d0">root &amp; master</data>
      <y:ShapeNode/>
    </node>
    <node id="n1"><data key="d0">child</data></node>
    <node id="n2"/>
    <edge source="n0" target="n1"></edge>
  </graph>
</graphml>"#;
    let g: Graph = Graph::from_graphml(xml, node_from_graphml).expect("real-world import");
    assert_eq!(g.all_ids().len(), 3);
    // declaration order: n0 -> 0, n1 -> 1, n2 -> 2
    assert_eq!(g.get(0).unwrap().name, "n0");
    assert_eq!(g.get(1).unwrap().name, "n1");
    assert_eq!(g.get(2).unwrap().name, "n2");
    // edges may reference nodes declared later in the document
    assert!(g.has_child(1, 2)); // n1 -> n2 (edge written first)
    assert!(g.has_child(0, 1)); // n0 -> n1 (expanded <edge></edge> form)
}

/// Label content is passed to `make_payload` (entities unescaped).
#[test]
fn graphml_label_passed_to_payload() {
    let xml = r#"<graphml xmlns="http://graphml.graphdrawing.org/xmlns">
  <graph id="G" edgedefault="directed">
    <node id="a"><data key="label">Tom &amp; Jerry &lt;3</data></node>
    <node id="b"><data key="label">second</data></node>
    <edge source="a" target="b"/>
  </graph>
</graphml>"#;
    let g: Graph = Graph::from_graphml(xml, |ix, _original, label| Node::new(ix, label))
        .expect("label import");
    assert_eq!(g.get(0).unwrap().name, "Tom & Jerry <3");
    assert_eq!(g.get(1).unwrap().name, "second");
}

#[test]
fn graphml_malformed_xml() {
    let err =
        Graph::<Multitree>::from_graphml("not xml at all <<<", node_from_graphml).unwrap_err();
    assert!(matches!(err, GraphMlError::Xml(_)));

    let err = Graph::<Multitree>::from_graphml(
        r#"<graphml><graph><node id="a"></graph></graphml>"#,
        node_from_graphml,
    )
    .unwrap_err();
    assert!(matches!(err, GraphMlError::Xml(_)));
}

#[test]
fn graphml_missing_required_attributes() {
    // node without id
    let err = Graph::<Multitree>::from_graphml(
        r#"<graphml><graph edgedefault="directed"><node/></graph></graphml>"#,
        node_from_graphml,
    )
    .unwrap_err();
    assert!(matches!(
        err,
        GraphMlError::MissingAttribute {
            element: "node",
            attribute: "id"
        }
    ));

    // edge without target
    let err = Graph::<Multitree>::from_graphml(
        r#"<graphml><graph edgedefault="directed">
             <node id="a"/><node id="b"/>
             <edge source="a"/>
           </graph></graphml>"#,
        node_from_graphml,
    )
    .unwrap_err();
    assert!(matches!(
        err,
        GraphMlError::MissingAttribute {
            element: "edge",
            attribute: "target"
        }
    ));
}

#[test]
fn graphml_duplicate_node_rejected() {
    let err = Graph::<Multitree>::from_graphml(
        r#"<graphml><graph edgedefault="directed">
             <node id="a"/><node id="a"/>
           </graph></graphml>"#,
        node_from_graphml,
    )
    .unwrap_err();
    assert!(matches!(err, GraphMlError::DuplicateNode(ref id) if id == "a"));
}

#[test]
fn graphml_unknown_endpoint_rejected() {
    let err = Graph::<Multitree>::from_graphml(
        r#"<graphml><graph edgedefault="directed">
             <node id="a"/>
             <edge source="a" target="ghost"/>
           </graph></graphml>"#,
        node_from_graphml,
    )
    .unwrap_err();
    assert!(matches!(err, GraphMlError::UnknownEndpoint(ref id) if id == "ghost"));
}

#[test]
fn graphml_undirected_rejected() {
    let err = Graph::<Multitree>::from_graphml(
        r#"<graphml><graph edgedefault="undirected">
             <node id="a"/><node id="b"/>
             <edge source="a" target="b"/>
           </graph></graphml>"#,
        node_from_graphml,
    )
    .unwrap_err();
    assert!(matches!(err, GraphMlError::UndirectedGraph));
}

#[test]
fn graphml_fail_closed_on_constraint_violations() {
    // cycle
    let err = Graph::<Multitree>::from_graphml(
        r#"<graphml><graph edgedefault="directed">
             <node id="a"/><node id="b"/>
             <edge source="a" target="b"/>
             <edge source="b" target="a"/>
           </graph></graphml>"#,
        node_from_graphml,
    )
    .unwrap_err();
    assert!(matches!(err, GraphMlError::InvalidLink(_)));

    // diamond (two paths a->d)
    let err = Graph::<Multitree>::from_graphml(
        r#"<graphml><graph edgedefault="directed">
             <node id="a"/><node id="b"/><node id="c"/><node id="d"/>
             <edge source="a" target="b"/>
             <edge source="a" target="c"/>
             <edge source="b" target="d"/>
             <edge source="c" target="d"/>
           </graph></graphml>"#,
        node_from_graphml,
    )
    .unwrap_err();
    assert!(matches!(err, GraphMlError::InvalidLink(_)));

    // self-loop
    let err = Graph::<Multitree>::from_graphml(
        r#"<graphml><graph edgedefault="directed">
             <node id="a"/>
             <edge source="a" target="a"/>
           </graph></graphml>"#,
        node_from_graphml,
    )
    .unwrap_err();
    assert!(matches!(err, GraphMlError::InvalidLink(_)));
}

#[test]
fn graphml_no_partial_graph_on_error() {
    // A valid prefix followed by an invalid link: the whole import fails,
    // no partial graph is returned (the error path returns no Graph at all).
    let result = Graph::<Multitree>::from_graphml(
        r#"<graphml><graph edgedefault="directed">
             <node id="a"/><node id="b"/><node id="c"/>
             <edge source="a" target="b"/>
             <edge source="b" target="c"/>
             <edge source="c" target="a"/>
           </graph></graphml>"#,
        node_from_graphml,
    );
    assert!(result.is_err());
}

#[test]
fn graphml_empty_graph() {
    let g: Graph = Graph::from_graphml(
        r#"<graphml><graph edgedefault="directed"></graph></graphml>"#,
        node_from_graphml,
    )
    .expect("empty import");
    assert_eq!(g.all_ids().len(), 0);
}

#[test]
fn graphml_custom_payload() {
    #[derive(Debug, Clone, PartialEq)]
    struct P {
        id: i64,
        original: String,
        label: String,
        parents: Vec<i64>,
        children: Vec<i64>,
    }
    impl mirt_core::NodeData<i64> for P {
        fn id(&self) -> i64 {
            self.id
        }
        fn set_id(&mut self, id: i64) {
            self.id = id;
        }
        fn parents(&self) -> &[i64] {
            &self.parents
        }
        fn children(&self) -> &[i64] {
            &self.children
        }
        fn add_parent(&mut self, id: i64) {
            self.parents.push(id);
        }
        fn add_child(&mut self, id: i64) {
            self.children.push(id);
        }
        fn remove_parent(&mut self, id: i64) {
            self.parents.retain(|&p| p != id);
        }
        fn remove_child(&mut self, id: i64) {
            self.children.retain(|&c| c != id);
        }
        fn clear_links(&mut self) {
            self.parents.clear();
            self.children.clear();
        }
    }

    let xml = r#"<graphml><graph edgedefault="directed">
         <node id="x"><data key="label">ex</data></node>
         <node id="y"><data key="label">why</data></node>
         <edge source="x" target="y"/>
       </graph></graphml>"#;
    let g: Graph<Multitree, P> = Graph::from_graphml(xml, |ix, original, label| P {
        id: ix,
        original: original.to_string(),
        label: label.to_string(),
        parents: Vec::new(),
        children: Vec::new(),
    })
    .expect("custom payload import");
    let rec = g.get(0).unwrap();
    assert_eq!(rec.original, "x");
    assert_eq!(rec.label, "ex");
    assert!(g.has_child(0, 1));
}

// ─── Auto-dispatched GraphML import (issue #7) ──────────────────────────────

use mirt_core::AutoImport;
use mirt_core::io::auto_from_graphml;

#[test]
fn auto_graphml_multitree_dispatches_to_multitree() {
    let xml = r#"<graphml><graph edgedefault="directed">
        <node id="a"/><node id="b"/><node id="c"/>
        <edge source="a" target="b"/>
        <edge source="a" target="c"/>
    </graph></graphml>"#;
    match auto_from_graphml::<Node, (), i64>(xml, node_from_graphml).expect("auto import") {
        AutoImport::Multitree(g) => {
            assert_eq!(g.all_ids().len(), 3);
            assert!(g.has_child(0, 1)); // a -> b (declaration order ids)
            assert!(g.has_child(0, 2)); // a -> c
        }
        other => panic!("expected Multitree, got {other:?}"),
    }
}

#[test]
fn auto_graphml_diamond_dispatches_to_dag() {
    let xml = r#"<graphml><graph edgedefault="directed">
        <node id="a"/><node id="b"/><node id="c"/><node id="d"/>
        <edge source="a" target="b"/>
        <edge source="a" target="c"/>
        <edge source="b" target="d"/>
        <edge source="c" target="d"/>
    </graph></graphml>"#;
    match auto_from_graphml::<Node, (), i64>(xml, node_from_graphml).expect("auto import") {
        AutoImport::Dag(g) => {
            assert_eq!(g.all_ids().len(), 4);
            assert!(g.has_child(1, 3)); // b -> d
            assert!(g.has_child(2, 3)); // c -> d
        }
        other => panic!("expected Dag, got {other:?}"),
    }
}

#[test]
fn auto_graphml_cycle_returns_witness_sequential_ids() {
    let xml = r#"<graphml><graph edgedefault="directed">
        <node id="a"/><node id="b"/><node id="c"/>
        <edge source="a" target="b"/>
        <edge source="b" target="c"/>
        <edge source="c" target="a"/>
    </graph></graphml>"#;
    match auto_from_graphml::<Node, (), i64>(xml, node_from_graphml).expect("auto import") {
        AutoImport::Cyclic { cycle } => {
            assert_eq!(cycle.len(), 3);
            // witness in sequential internal ids (declaration order):
            // a=0, b=1, c=2; input links (0,1), (1,2), (2,0)
            let links: std::collections::HashSet<(i64, i64)> =
                [(0, 1), (1, 2), (2, 0)].into_iter().collect();
            for w in cycle.windows(2) {
                assert!(links.contains(&(w[0], w[1])), "bad witness step");
            }
            assert!(links.contains(&(*cycle.last().unwrap(), cycle[0])));
        }
        other => panic!("expected Cyclic, got {other:?}"),
    }
}

#[test]
fn auto_graphml_undeclared_endpoint_still_rejected() {
    // classification tolerates the undeclared endpoint (fresh id), but the
    // selected reader must still reject it with UnknownEndpoint
    let xml = r#"<graphml><graph edgedefault="directed">
        <node id="a"/>
        <edge source="a" target="ghost"/>
    </graph></graphml>"#;
    let err = auto_from_graphml::<Node, (), i64>(xml, node_from_graphml).unwrap_err();
    assert!(matches!(err, GraphMlError::UnknownEndpoint(ref id) if id == "ghost"));
}

// ─── Cyclic inputs must not short-circuit validation (MAJOR fix) ──────────
// The cyclic branch returns a witness without calling the fail-closed
// reader; the reader's constraint-independent guarantees are now mirrored
// upfront. Each test below pairs an explicit cycle (a ↔ b) with one
// structural violation and asserts the structured error, not a witness.
// (The acyclic case above is the pre-existing test.)

#[test]
fn auto_graphml_cyclic_undeclared_endpoint_rejected() {
    let xml = r#"<graphml><graph edgedefault="directed">
        <node id="a"/><node id="b"/>
        <edge source="a" target="b"/><edge source="b" target="a"/>
        <edge source="b" target="ghost"/>
    </graph></graphml>"#;
    let err = auto_from_graphml::<Node, (), i64>(xml, node_from_graphml).unwrap_err();
    assert!(matches!(err, GraphMlError::UnknownEndpoint(ref id) if id == "ghost"));
}

#[test]
fn auto_graphml_cyclic_self_loop_rejected() {
    let xml = r#"<graphml><graph edgedefault="directed">
        <node id="a"/><node id="b"/>
        <edge source="a" target="b"/><edge source="b" target="a"/>
        <edge source="a" target="a"/>
    </graph></graphml>"#;
    let err = auto_from_graphml::<Node, (), i64>(xml, node_from_graphml).unwrap_err();
    assert!(matches!(
        err,
        GraphMlError::InvalidLink(mirt_core::model::LinkError::SelfLoop)
    ));
}

#[test]
fn auto_graphml_cyclic_duplicate_edge_rejected() {
    let xml = r#"<graphml><graph edgedefault="directed">
        <node id="a"/><node id="b"/>
        <edge source="a" target="b"/><edge source="b" target="a"/>
        <edge source="a" target="b"/>
    </graph></graphml>"#;
    let err = auto_from_graphml::<Node, (), i64>(xml, node_from_graphml).unwrap_err();
    assert!(matches!(
        err,
        GraphMlError::InvalidLink(mirt_core::model::LinkError::AlreadyExists)
    ));
}

#[test]
fn auto_graphml_cyclic_invalid_payload_rejected() {
    // make_payload reports an id different from the internal id → payload
    // contract violated; the cyclic branch must reject it too.
    let xml = r#"<graphml><graph edgedefault="directed">
        <node id="a"/><node id="b"/>
        <edge source="a" target="b"/><edge source="b" target="a"/>
    </graph></graphml>"#;
    let err = auto_from_graphml::<Node, (), i64>(xml, |ix, original, _label| {
        Node::new(ix + 1000, original)
    })
    .unwrap_err();
    assert!(matches!(err, GraphMlError::InvalidPayload(_)));
}

#[test]
fn auto_graphml_cyclic_duplicate_nodes_rejected() {
    // parse_graphml already rejects duplicate ids; pin the guarantee on a
    // cyclic input too (the cyclic branch must not escape it).
    let xml = r#"<graphml><graph edgedefault="directed">
        <node id="a"/><node id="a"/><node id="b"/>
        <edge source="a" target="b"/><edge source="b" target="a"/>
    </graph></graphml>"#;
    let err = auto_from_graphml::<Node, (), i64>(xml, node_from_graphml).unwrap_err();
    assert!(matches!(err, GraphMlError::DuplicateNode(ref id) if id == "a"));
}

#[test]
fn auto_graphml_cyclic_valid_still_witnesses_and_calls_payload_once() {
    // Control: a valid cyclic input still returns the witness, and
    // make_payload is called exactly once per node.
    use std::cell::Cell;
    let calls = Cell::new(0usize);
    let xml = r#"<graphml><graph edgedefault="directed">
        <node id="a"/><node id="b"/>
        <edge source="a" target="b"/><edge source="b" target="a"/>
    </graph></graphml>"#;
    let result = auto_from_graphml::<Node, (), i64>(xml, |ix, original, label| {
        calls.set(calls.get() + 1);
        node_from_graphml(ix, original, label)
    });
    match result.expect("auto import") {
        AutoImport::Cyclic { cycle } => assert_eq!(cycle.len(), 2),
        other => panic!("expected Cyclic, got {other:?}"),
    }
    assert_eq!(calls.get(), 2, "make_payload must be called once per node");
}

// ─── Fully routed GraphML import: cyclic data -> petgraph (issue #7) ────────

#[cfg(feature = "petgraph-compat")]
mod routed {
    use super::*;
    use mirt_core::RoutedImport;
    use mirt_core::io::routed_from_graphml;

    #[test]
    fn routed_graphml_multitree() {
        let xml = r#"<graphml><graph edgedefault="directed">
            <node id="a"/><node id="b"/>
            <edge source="a" target="b"/>
        </graph></graphml>"#;
        match routed_from_graphml::<Node, (), i64>(xml, node_from_graphml).expect("routed import") {
            RoutedImport::Multitree(g) => {
                assert_eq!(g.all_ids().len(), 2);
                assert!(g.has_child(0, 1));
            }
            other => panic!("expected Multitree, got {other:?}"),
        }
    }

    #[test]
    fn routed_graphml_diamond_dispatches_to_dag() {
        let xml = r#"<graphml><graph edgedefault="directed">
            <node id="a"/><node id="b"/><node id="c"/><node id="d"/>
            <edge source="a" target="b"/>
            <edge source="a" target="c"/>
            <edge source="b" target="d"/>
            <edge source="c" target="d"/>
        </graph></graphml>"#;
        match routed_from_graphml::<Node, (), i64>(xml, node_from_graphml).expect("routed import") {
            RoutedImport::Dag(g) => {
                assert_eq!(g.all_ids().len(), 4);
                assert!(g.has_child(1, 3));
            }
            other => panic!("expected Dag, got {other:?}"),
        }
    }

    #[test]
    fn routed_graphml_cycle_goes_to_petgraph() {
        let xml = r#"<graphml><graph edgedefault="directed">
            <node id="a"><data key="label">A</data></node>
            <node id="b"><data key="label">B</data></node>
            <node id="c"><data key="label">C</data></node>
            <edge source="a" target="b"/>
            <edge source="b" target="c"/>
            <edge source="c" target="a"/>
        </graph></graphml>"#;
        match routed_from_graphml::<Node, (), i64>(xml, node_from_graphml).expect("routed import") {
            RoutedImport::Petgraph(pg) => {
                assert_eq!(pg.node_count(), 3);
                assert_eq!(pg.edge_count(), 3);
                assert!(petgraph::algo::is_cyclic_directed(&pg));
                // original string ids preserved in the payloads
                let mut names: Vec<&str> = pg
                    .node_indices()
                    .filter_map(|i| pg.node_weight(i).map(|n| n.name.as_str()))
                    .collect();
                names.sort_unstable();
                assert_eq!(names, vec!["a", "b", "c"]);
            }
            other => panic!("expected Petgraph, got {other:?}"),
        }
    }

    #[test]
    fn routed_graphml_duplicates_still_rejected() {
        let xml = r#"<graphml><graph edgedefault="directed">
            <node id="a"/><node id="a"/>
        </graph></graphml>"#;
        let err = routed_from_graphml::<Node, (), i64>(xml, node_from_graphml).unwrap_err();
        assert!(matches!(err, GraphMlError::DuplicateNode(ref id) if id == "a"));
    }

    /// MAJOR fix (follow-up of MR #140, which left `routed_*` unchanged): the
    /// petgraph branch must not silently accept a self-loop. Pre-fix a cyclic
    /// input carrying a self-loop was routed to petgraph, which accepts it —
    /// while `auto_from_graphml` rejects the same input upfront.
    #[test]
    fn routed_graphml_cycle_with_selfloop_rejected() {
        let xml = r#"<graphml><graph edgedefault="directed">
            <node id="a"/><node id="b"/>
            <edge source="a" target="b"/><edge source="b" target="a"/><edge source="a" target="a"/>
        </graph></graphml>"#;
        let err = routed_from_graphml::<Node, (), i64>(xml, node_from_graphml).unwrap_err();
        assert!(
            matches!(err, GraphMlError::InvalidLink(LinkError::SelfLoop)),
            "expected SelfLoop, got {err:?}"
        );
    }

    /// Duplicate edges must be rejected on the petgraph branch too (pre-fix
    /// they became silent parallel petgraph edges).
    #[test]
    fn routed_graphml_cycle_with_duplicate_edge_rejected() {
        let xml = r#"<graphml><graph edgedefault="directed">
            <node id="a"/><node id="b"/>
            <edge source="a" target="b"/><edge source="b" target="a"/><edge source="a" target="b"/>
        </graph></graphml>"#;
        let err = routed_from_graphml::<Node, (), i64>(xml, node_from_graphml).unwrap_err();
        assert!(
            matches!(err, GraphMlError::InvalidLink(LinkError::AlreadyExists)),
            "expected AlreadyExists, got {err:?}"
        );
    }

    /// The payload contract (payload id matches, no pre-filled adjacency) must
    /// hold on the petgraph branch too — pre-fix an invalid payload was
    /// silently stored without error.
    #[test]
    fn routed_graphml_cycle_with_invalid_payload_rejected() {
        let xml = r#"<graphml><graph edgedefault="directed">
            <node id="a"/><node id="b"/>
            <edge source="a" target="b"/><edge source="b" target="a"/>
        </graph></graphml>"#;
        let err = routed_from_graphml::<Node, (), i64>(xml, |ix, original, _label| {
            Node::new(ix + 1000, original) // payload id != internal id
        })
        .unwrap_err();
        assert!(
            matches!(err, GraphMlError::InvalidPayload(_)),
            "expected InvalidPayload, got {err:?}"
        );
    }

    /// Control: the documented escape hatch is KEPT — an undeclared endpoint
    /// on a cyclic input is still tolerated on the petgraph branch (node added
    /// on the fly with an empty label), unlike `auto_from_graphml` which
    /// rejects it upfront. Only self-loops, duplicate edges and invalid
    /// payloads are now rejected.
    #[test]
    fn routed_graphml_cycle_with_undeclared_endpoint_still_tolerated() {
        let xml = r#"<graphml><graph edgedefault="directed">
            <node id="a"/><node id="b"/>
            <edge source="a" target="b"/><edge source="b" target="a"/><edge source="b" target="zz"/>
        </graph></graphml>"#;
        match routed_from_graphml::<Node, (), i64>(xml, node_from_graphml).expect("routed import") {
            RoutedImport::Petgraph(pg) => {
                // 2 declared + 1 on the fly ("zz")
                assert_eq!(pg.node_count(), 3);
                assert_eq!(pg.edge_count(), 3);
                assert!(petgraph::algo::is_cyclic_directed(&pg));
            }
            other => panic!("expected Petgraph, got {other:?}"),
        }
    }
}

// ─── Fail-closed hardening (review-io constats 2, 3, 4) ─────────────────────

/// Build a directed GraphML document declaring `n` self-closing nodes.
fn graphml_with_n_nodes(n: usize) -> String {
    use std::fmt::Write as _;
    let mut xml = String::from(r#"<graphml><graph edgedefault="directed">"#);
    for i in 0..n {
        write!(xml, r#"<node id="n{i}"/>"#).expect("write to String infallible");
    }
    xml.push_str("</graph></graphml>");
    xml
}

/// Constat 2: more declared nodes than `Ix` can represent — sequential
/// internal ids would saturate and `add_node` would silently replace earlier
/// nodes (70 000 nodes with `Ix = u16` used to import as `Ok` with only
/// 65 536 nodes). The import must fail with `IdSpaceExhausted`.
#[test]
fn graphml_id_space_exhausted_rejected() {
    type G16 = Graph<Multitree, Node<u16>, (), u16>;
    let xml = graphml_with_n_nodes(70_000);
    let err = G16::from_graphml(&xml, |ix, original, _label| Node::new(ix, original)).unwrap_err();
    assert!(
        matches!(err, GraphMlError::IdSpaceExhausted { declared: 70_000 }),
        "expected IdSpaceExhausted, got {err:?}"
    );

    // boundary: exactly u16::MAX + 1 nodes fits (internal ids 0..=65535)
    let xml = graphml_with_n_nodes(65_536);
    let g = G16::from_graphml(&xml, |ix, original, _label| Node::new(ix, original))
        .expect("65536 nodes fit in u16 ids");
    assert_eq!(g.all_ids().len(), 65_536);
}

/// The auto-dispatched GraphML reader must reject an exhausted id space too
/// (its classification mapping used to saturate ids silently).
#[test]
fn auto_graphml_id_space_exhausted_rejected() {
    let xml = graphml_with_n_nodes(70_000);
    let err = auto_from_graphml::<Node<u16>, (), u16>(&xml, |ix, original, _label| {
        Node::new(ix, original)
    })
    .unwrap_err();
    assert!(
        matches!(err, GraphMlError::IdSpaceExhausted { declared: 70_000 }),
        "expected IdSpaceExhausted, got {err:?}"
    );
}

/// Constat 3: a nested `<node>` used to overwrite the outer node being read,
/// silently losing it. Nesting must be rejected.
#[test]
fn graphml_nested_node_rejected() {
    // expanded inner form: `<node id="a"><node id="b">x</node></node>` used
    // to import as Ok with a single node (a lost)
    let xml = r#"<graphml><graph edgedefault="directed">
        <node id="a"><node id="b">x</node></node>
    </graph></graphml>"#;
    let err = Graph::<Multitree>::from_graphml(xml, node_from_graphml).unwrap_err();
    assert!(
        matches!(err, GraphMlError::Xml(ref msg) if msg.contains("nested")),
        "expected nested-<node> Xml error, got {err:?}"
    );

    // self-closing inner form
    let xml = r#"<graphml><graph edgedefault="directed">
        <node id="a"><node id="b"/></node>
    </graph></graphml>"#;
    let err = Graph::<Multitree>::from_graphml(xml, node_from_graphml).unwrap_err();
    assert!(
        matches!(err, GraphMlError::Xml(ref msg) if msg.contains("nested")),
        "expected nested-<node> Xml error, got {err:?}"
    );
}

/// Constat 4: `edgedefault` is checked on both `Start` and `Empty` `<graph>`,
/// trimmed, and any value other than `directed` is rejected — a non-directed
/// document must never be imported by silently inventing an orientation.
#[test]
fn graphml_edgedefault_strictly_directed() {
    let doc = |attr: &str| {
        format!(
            r#"<graphml><graph {attr}>
                 <node id="a"/><node id="b"/>
                 <edge source="a" target="b"/>
               </graph></graphml>"#
        )
    };
    // padded / differently-cased "undirected" -> UndirectedGraph
    for attr in [
        r#"edgedefault=" undirected""#,
        r#"edgedefault="undirected ""#,
        r#"edgedefault="Undirected""#,
    ] {
        let err = Graph::<Multitree>::from_graphml(&doc(attr), node_from_graphml).unwrap_err();
        assert!(
            matches!(err, GraphMlError::UndirectedGraph),
            "attr {attr} must be rejected as undirected, got {err:?}"
        );
    }
    // any other non-"directed" value -> structured rejection (not a silent
    // directed import)
    for attr in [r#"edgedefault="foo""#, r#"edgedefault="""#] {
        let err = Graph::<Multitree>::from_graphml(&doc(attr), node_from_graphml).unwrap_err();
        assert!(
            matches!(err, GraphMlError::Xml(_)),
            "attr {attr} must be rejected, got {err:?}"
        );
    }
    // self-closing `<graph .../>` (Empty event) is checked too
    let err = Graph::<Multitree>::from_graphml(
        r#"<graphml><graph edgedefault="undirected"/></graphml>"#,
        node_from_graphml,
    )
    .unwrap_err();
    assert!(
        matches!(err, GraphMlError::UndirectedGraph),
        "self-closing undirected <graph/> must be rejected, got {err:?}"
    );
    // "directed" (optionally padded) or absent -> accepted
    for attr in [
        r#"edgedefault="directed""#,
        r#"edgedefault="  directed  ""#,
        "",
    ] {
        let g = Graph::<Multitree>::from_graphml(&doc(attr), node_from_graphml)
            .expect("directed (or absent) edgedefault accepted");
        assert_eq!(g.all_ids().len(), 2);
        assert!(g.has_child(0, 1));
    }
}

/// Routed GraphML: an exhausted id space must be rejected even on the petgraph
/// branch (cyclic input), where payload ids used to saturate silently.
#[cfg(feature = "petgraph-compat")]
mod routed_p1 {
    use super::*;
    use mirt_core::io::routed_from_graphml;

    #[test]
    fn routed_graphml_id_space_exhausted_rejected_in_petgraph_branch() {
        use std::fmt::Write as _;
        let mut xml = String::from(r#"<graphml><graph edgedefault="directed">"#);
        for i in 0..70_000 {
            write!(xml, r#"<node id="n{i}"/>"#).expect("write to String infallible");
        }
        // a cycle so the input takes the petgraph branch
        xml.push_str(r#"<edge source="n0" target="n1"/><edge source="n1" target="n0"/>"#);
        xml.push_str("</graph></graphml>");
        let err = routed_from_graphml::<Node<u16>, (), u16>(&xml, |ix, original, _label| {
            Node::new(ix, original)
        })
        .unwrap_err();
        assert!(
            matches!(err, GraphMlError::IdSpaceExhausted { declared: 70_000 }),
            "expected IdSpaceExhausted, got {err:?}"
        );
    }
}
