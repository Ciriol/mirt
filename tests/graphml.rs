//! Integration tests for the GraphML reader (issue #42, phase 5).

#![cfg(all(feature = "graphml", not(feature = "unchecked")))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::GraphMlError;
use mirt_core::constraints::Multitree;
use mirt_core::model::{Graph, Node};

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
}
