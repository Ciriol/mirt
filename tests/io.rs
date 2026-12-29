//! Integration tests for the `node-link-json` reader (issue #42, phase 5).

#![cfg(all(feature = "node-link-json", not(feature = "unchecked")))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::NodeLinkError;
use mirt_core::constraints::{Dag, Multitree};
use mirt_core::model::{Graph, LinkError, Node};

fn node(id: i64, name: &str) -> Node {
    Node::new(id, name)
}

/// Structural round-trip: ids and links survive `to_node_link_json` =
/// `from_node_link_json` (labels are Debug strings — lossy by design, the
/// payload constructor receives them as opaque strings).
#[test]
fn node_link_json_structural_round_trip() {
    let mut g: Graph = Graph::new();
    for (id, name) in [(1, "a"), (2, "b"), (3, "c"), (4, "d")] {
        g.add_node(node(id, name));
    }
    g.link(1, 2).unwrap();
    g.link(1, 3).unwrap();
    g.link(2, 4).unwrap();
    g.link(3, 4).unwrap_err(); // diamond rejected in strict multitree

    let json = g.to_node_link_json();
    let back: Graph = Graph::from_node_link_json(&json, node).expect("round-trip read");
    assert_eq!(back.all_ids(), g.all_ids());
    assert_eq!(back.weights().len(), g.weights().len());
    for &(a, b) in g.weights().keys() {
        assert!(back.has_child(a, b), "missing edge {a}->{b}");
    }
    // labels are the Debug strings of the original payloads (lossy)
    assert!(back.get(1).unwrap().name.contains("Node {"));
}

#[test]
fn node_link_json_accepts_networkx_style_extra_fields() {
    // networkx node_link_data exports carry extra attributes; they are ignored
    let json = r#"{
        "directed": true,
        "multigraph": false,
        "nodes": [
            {"id": 1, "label": "root", "title": "Root node", "extra": 42},
            {"id": 2},
            {"id": 3, "label": "leaf"}
        ],
        "links": [
            {"source": 1, "target": 2, "weight": 9.9},
            {"source": 1, "target": 3, "key": 0}
        ]
    }"#;
    let g: Graph = Graph::from_node_link_json(json, node).expect("networkx-style import");
    assert_eq!(g.all_ids().len(), 3);
    assert_eq!(g.get(1).unwrap().name, "root");
    assert_eq!(g.get(2).unwrap().name, ""); // missing label -> ""
    assert!(g.has_child(1, 2));
    assert!(g.has_child(1, 3));
    // weights are not carried by this format -> E::default()
    assert_eq!(g.weights().len(), 2);
}

#[test]
fn node_link_json_malformed_input() {
    let err = Graph::<Multitree>::from_node_link_json("not json", node).unwrap_err();
    assert!(matches!(err, NodeLinkError::Json(_)));

    // schema mismatch: links referencing missing field
    let err = Graph::<Multitree>::from_node_link_json(
        r#"{"nodes":[{"id":1}],"links":[{"source":1}]}"#,
        node,
    )
    .unwrap_err();
    assert!(matches!(err, NodeLinkError::Json(_)));

    // negative ids are rejected by the schema (usize)
    let err = Graph::<Multitree>::from_node_link_json(r#"{"nodes":[{"id":-1}],"links":[]}"#, node)
        .unwrap_err();
    assert!(matches!(err, NodeLinkError::Json(_)));
}

#[test]
fn node_link_json_duplicate_node_rejected() {
    let json = r#"{"nodes":[{"id":1},{"id":1}],"links":[]}"#;
    let err = Graph::<Multitree>::from_node_link_json(json, node).unwrap_err();
    assert!(matches!(err, NodeLinkError::DuplicateNode(1)));
}

#[test]
fn node_link_json_fail_closed_on_constraint_violations() {
    // unknown endpoint
    let json = r#"{"nodes":[{"id":1}],"links":[{"source":1,"target":99}]}"#;
    let err = Graph::<Multitree>::from_node_link_json(json, node).unwrap_err();
    assert!(matches!(
        err,
        NodeLinkError::InvalidLink(LinkError::NodeNotFound(99))
    ));

    // cycle: rejected under both Multitree and Dag constraints
    let json = r#"{"nodes":[{"id":1},{"id":2}],"links":[{"source":1,"target":2},{"source":2,"target":1}]}"#;
    let err = Graph::<Multitree>::from_node_link_json(json, node).unwrap_err();
    assert!(matches!(err, NodeLinkError::InvalidLink(LinkError::Cycle)));
    let err = Graph::<Dag>::from_node_link_json(json, node).unwrap_err();
    assert!(matches!(err, NodeLinkError::InvalidLink(LinkError::Cycle)));

    // diamond: rejected under strict Multitree, accepted under Dag
    let json = r#"{"nodes":[{"id":1},{"id":2},{"id":3},{"id":4}],"links":[{"source":1,"target":2},{"source":1,"target":3},{"source":2,"target":4},{"source":3,"target":4}]}"#;
    let err = Graph::<Multitree>::from_node_link_json(json, node).unwrap_err();
    assert!(matches!(
        err,
        NodeLinkError::InvalidLink(LinkError::Diamond)
    ));
    let g = Graph::<Dag>::from_node_link_json(json, node).expect("diamond allowed under Dag");
    assert_eq!(g.weights().len(), 4);
    assert_eq!(g.count_paths(1, 4), 2);
}

#[test]
fn node_link_json_no_partial_graph_on_error() {
    // a valid prefix followed by an invalid link: the whole import fails,
    // no partial graph is returned (Result-based API)
    let json = r#"{"nodes":[{"id":1},{"id":2},{"id":3}],"links":[{"source":1,"target":2},{"source":2,"target":1}]}"#;
    let res = Graph::<Multitree>::from_node_link_json(json, node);
    assert!(res.is_err());
}

#[test]
fn node_link_json_custom_payload_and_weights() {
    // custom payload type + weighted edges default to E::default()
    #[derive(Debug, Clone, PartialEq)]
    struct P {
        id: i64,
        tag: String,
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

    let json = r#"{"nodes":[{"id":1,"label":"x"},{"id":2,"label":"y"}],"links":[{"source":1,"target":2}]}"#;
    let g: Graph<Multitree, P, f64> = Graph::from_node_link_json(json, |id, label| P {
        id,
        tag: label.to_string(),
        parents: Vec::new(),
        children: Vec::new(),
    })
    .expect("custom payload import");
    assert_eq!(g.get(1).unwrap().tag, "x");
    assert!(g.has_child(1, 2));
    assert_eq!(g.edge_weight(1, 2), Some(&0.0)); // E::default()
}

// ─── Auto-dispatched import (issue #7, detect + dispatch) ───────────────────

use mirt_core::AutoImport;
use mirt_core::io::auto_from_node_link_json;

#[test]
fn auto_json_multitree_dispatches_to_multitree() {
    let json = r#"{
        "nodes": [{"id": 1, "label": "a"}, {"id": 2, "label": "b"}, {"id": 3, "label": "c"}],
        "links": [{"source": 1, "target": 2}, {"source": 1, "target": 3}]
    }"#;
    match auto_from_node_link_json::<Node, (), i64>(json, node).expect("auto import") {
        AutoImport::Multitree(g) => {
            assert_eq!(g.all_ids().len(), 3);
            assert!(g.has_child(1, 2));
            assert!(g.has_child(1, 3));
            assert_eq!(g.get(1).map(|n| n.name.as_str()), Some("a"));
        }
        other => panic!("expected Multitree, got {other:?}"),
    }
}

#[test]
fn auto_json_forest_dispatches_to_multitree() {
    // forest: two disjoint components (1 -> 2) and (3 -> 4)
    let json = r#"{
        "nodes": [{"id": 1}, {"id": 2}, {"id": 3}, {"id": 4}],
        "links": [{"source": 1, "target": 2}, {"source": 3, "target": 4}]
    }"#;
    match auto_from_node_link_json::<Node, (), i64>(json, node).expect("auto import") {
        AutoImport::Multitree(g) => {
            assert_eq!(g.all_ids().len(), 4);
            assert!(g.has_child(1, 2));
            assert!(g.has_child(3, 4));
        }
        other => panic!("expected Multitree for a forest, got {other:?}"),
    }
}

#[test]
fn auto_json_diamond_dispatches_to_dag() {
    let json = r#"{
        "nodes": [{"id": 1}, {"id": 2}, {"id": 3}, {"id": 4}],
        "links": [
            {"source": 1, "target": 2}, {"source": 1, "target": 3},
            {"source": 2, "target": 4}, {"source": 3, "target": 4}
        ]
    }"#;
    match auto_from_node_link_json::<Node, (), i64>(json, node).expect("auto import") {
        AutoImport::Dag(g) => {
            assert_eq!(g.all_ids().len(), 4);
            assert!(g.has_child(2, 4));
            assert!(g.has_child(3, 4));
        }
        other => panic!("expected Dag, got {other:?}"),
    }
}

#[test]
fn auto_json_cycle_returns_witness_no_graph() {
    let json = r#"{
        "nodes": [{"id": 1}, {"id": 2}, {"id": 3}],
        "links": [
            {"source": 1, "target": 2},
            {"source": 2, "target": 3},
            {"source": 3, "target": 1}
        ]
    }"#;
    match auto_from_node_link_json::<Node, (), i64>(json, node).expect("auto import") {
        AutoImport::Cyclic { cycle } => {
            assert_eq!(cycle.len(), 3);
            // witness steps must be real input links (incl. last -> first)
            let links: std::collections::HashSet<(i64, i64)> =
                [(1, 2), (2, 3), (3, 1)].into_iter().collect();
            for w in cycle.windows(2) {
                assert!(links.contains(&(w[0], w[1])), "bad witness step");
            }
            assert!(links.contains(&(*cycle.last().unwrap(), cycle[0])));
        }
        other => panic!("expected Cyclic, got {other:?}"),
    }
}

#[test]
fn auto_json_still_rejects_malformed_and_duplicates() {
    // malformed JSON -> the underlying reader's error
    assert!(auto_from_node_link_json::<Node, (), i64>("not json", node).is_err());
    // duplicate node ids -> NodeLinkError::DuplicateNode (classification
    // tolerates them, construction rejects them)
    let json = r#"{"nodes":[{"id":1},{"id":1}],"links":[]}"#;
    let err = auto_from_node_link_json::<Node, (), i64>(json, node).unwrap_err();
    assert!(matches!(err, NodeLinkError::DuplicateNode(1)));
}

// ─── Cyclic inputs must not short-circuit validation (MAJOR fix) ──────────
// The cyclic branch returns a witness without calling the fail-closed
// reader; the reader's constraint-independent guarantees are now mirrored
// upfront. Each test below pairs an explicit cycle (1 ↔ 2) with one
// structural violation and asserts the structured error, not a witness.

#[test]
fn auto_json_cyclic_duplicate_nodes_rejected() {
    let json = r#"{"nodes":[{"id":1},{"id":1},{"id":2}],
        "links":[{"source":1,"target":2},{"source":2,"target":1}]}"#;
    let err = auto_from_node_link_json::<Node, (), i64>(json, node).unwrap_err();
    assert!(matches!(err, NodeLinkError::DuplicateNode(1)));
}

#[test]
fn auto_json_cyclic_undeclared_endpoint_rejected() {
    let json = r#"{"nodes":[{"id":1},{"id":2}],
        "links":[{"source":1,"target":2},{"source":2,"target":1},{"source":2,"target":3}]}"#;
    let err = auto_from_node_link_json::<Node, (), i64>(json, node).unwrap_err();
    assert!(matches!(
        err,
        NodeLinkError::InvalidLink(LinkError::NodeNotFound(3))
    ));
}

#[test]
fn auto_json_cyclic_self_loop_rejected() {
    let json = r#"{"nodes":[{"id":1},{"id":2}],
        "links":[{"source":1,"target":2},{"source":2,"target":1},{"source":1,"target":1}]}"#;
    let err = auto_from_node_link_json::<Node, (), i64>(json, node).unwrap_err();
    assert!(matches!(
        err,
        NodeLinkError::InvalidLink(LinkError::SelfLoop)
    ));
}

#[test]
fn auto_json_cyclic_duplicate_link_rejected() {
    let json = r#"{"nodes":[{"id":1},{"id":2}],
        "links":[{"source":1,"target":2},{"source":2,"target":1},{"source":1,"target":2}]}"#;
    let err = auto_from_node_link_json::<Node, (), i64>(json, node).unwrap_err();
    assert!(matches!(
        err,
        NodeLinkError::InvalidLink(LinkError::AlreadyExists)
    ));
}

#[test]
fn auto_json_cyclic_invalid_payload_rejected() {
    // make_payload reports an id different from the internal id → payload
    // contract violated; the cyclic branch must reject it too (the reader
    // is not called on that branch).
    let json = r#"{"nodes":[{"id":1},{"id":2}],
        "links":[{"source":1,"target":2},{"source":2,"target":1}]}"#;
    let err =
        auto_from_node_link_json::<Node, (), i64>(json, |id, label| Node::new(id + 1000, label))
            .unwrap_err();
    assert!(matches!(err, NodeLinkError::InvalidPayload(_)));
}

#[test]
fn auto_json_cyclic_valid_still_witnesses_and_calls_payload_once() {
    // Control: a valid cyclic input still returns the witness, and
    // make_payload is called exactly once per node (no double call introduced
    // by the upfront validation).
    use std::cell::Cell;
    let calls = Cell::new(0usize);
    let json = r#"{"nodes":[{"id":1},{"id":2}],
        "links":[{"source":1,"target":2},{"source":2,"target":1}]}"#;
    let result = auto_from_node_link_json::<Node, (), i64>(json, |id, label| {
        calls.set(calls.get() + 1);
        node(id, label)
    });
    match result.expect("auto import") {
        AutoImport::Cyclic { cycle } => assert_eq!(cycle.len(), 2),
        other => panic!("expected Cyclic, got {other:?}"),
    }
    assert_eq!(calls.get(), 2, "make_payload must be called once per node");
}

// ─── Fully routed import: cyclic data -> petgraph (issue #7 complete) ───────

#[cfg(feature = "petgraph-compat")]
mod routed {
    use super::*;
    use mirt_core::RoutedImport;
    use mirt_core::io::routed_from_node_link_json;

    #[test]
    fn routed_json_multitree() {
        let json = r#"{
            "nodes": [{"id": 1, "label": "a"}, {"id": 2, "label": "b"}],
            "links": [{"source": 1, "target": 2}]
        }"#;
        match routed_from_node_link_json::<Node, (), i64>(json, node).expect("routed import") {
            RoutedImport::Multitree(g) => {
                assert_eq!(g.all_ids().len(), 2);
                assert!(g.has_child(1, 2));
            }
            other => panic!("expected Multitree, got {other:?}"),
        }
    }

    #[test]
    fn routed_json_diamond_dispatches_to_dag() {
        let json = r#"{
            "nodes": [{"id": 1}, {"id": 2}, {"id": 3}, {"id": 4}],
            "links": [
                {"source": 1, "target": 2}, {"source": 1, "target": 3},
                {"source": 2, "target": 4}, {"source": 3, "target": 4}
            ]
        }"#;
        match routed_from_node_link_json::<Node, (), i64>(json, node).expect("routed import") {
            RoutedImport::Dag(g) => {
                assert_eq!(g.all_ids().len(), 4);
                assert!(g.has_child(2, 4));
            }
            other => panic!("expected Dag, got {other:?}"),
        }
    }

    #[test]
    fn routed_json_cycle_goes_to_petgraph() {
        let json = r#"{
            "nodes": [{"id": 1, "label": "a"}, {"id": 2, "label": "b"}, {"id": 3, "label": "c"}],
            "links": [
                {"source": 1, "target": 2},
                {"source": 2, "target": 3},
                {"source": 3, "target": 1}
            ]
        }"#;
        match routed_from_node_link_json::<Node, (), i64>(json, node).expect("routed import") {
            RoutedImport::Petgraph(pg) => {
                assert_eq!(pg.node_count(), 3);
                assert_eq!(pg.edge_count(), 3);
                assert!(
                    petgraph::algo::is_cyclic_directed(&pg),
                    "routed graph must keep the cycle"
                );
                // payloads preserved (mirt id lives in the payload)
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
    fn routed_json_cycle_with_undeclared_endpoint_adds_node_on_the_fly() {
        let json = r#"{
            "nodes": [{"id": 1}, {"id": 2}],
            "links": [
                {"source": 1, "target": 2},
                {"source": 2, "target": 1},
                {"source": 2, "target": 99}
            ]
        }"#;
        match routed_from_node_link_json::<Node, (), i64>(json, node).expect("routed import") {
            RoutedImport::Petgraph(pg) => {
                // 2 declared + 1 on-the-fly (99)
                assert_eq!(pg.node_count(), 3);
                assert_eq!(pg.edge_count(), 3);
                assert!(petgraph::algo::is_cyclic_directed(&pg));
            }
            other => panic!("expected Petgraph, got {other:?}"),
        }
    }

    #[test]
    fn routed_json_duplicates_still_rejected() {
        let json = r#"{"nodes":[{"id":1},{"id":1}],"links":[]}"#;
        let err = routed_from_node_link_json::<Node, (), i64>(json, node).unwrap_err();
        assert!(matches!(err, NodeLinkError::DuplicateNode(1)));
    }

    #[test]
    fn routed_json_id_out_of_range_rejected_even_in_petgraph_branch() {
        // cyclic input takes the petgraph branch: out-of-range file ids must
        // still be rejected there (they used to saturate into payload ids)
        let json = r#"{"nodes":[{"id":1},{"id":2}],"links":[{"source":1,"target":2},{"source":2,"target":1},{"source":2,"target":70000}]}"#;
        let err = routed_from_node_link_json::<Node<u16>, (), u16>(json, |id, label| {
            Node::new(id, label)
        })
        .unwrap_err();
        assert!(
            matches!(err, NodeLinkError::IdOutOfRange { file_id: 70000 }),
            "expected IdOutOfRange, got {err:?}"
        );
        // out-of-range declared node id (would saturate in the seen-set too)
        let json = r#"{"nodes":[{"id":1},{"id":70000}],"links":[{"source":1,"target":70000},{"source":70000,"target":1}]}"#;
        let err = routed_from_node_link_json::<Node<u16>, (), u16>(json, |id, label| {
            Node::new(id, label)
        })
        .unwrap_err();
        assert!(
            matches!(err, NodeLinkError::IdOutOfRange { file_id: 70000 }),
            "expected IdOutOfRange, got {err:?}"
        );
    }

    /// MAJOR fix (follow-up of MR #140, which left `routed_*` unchanged): the
    /// petgraph branch must not silently accept a self-loop. Pre-fix a cyclic
    /// input carrying a self-loop was routed to petgraph, which accepts it —
    /// while `auto_from_node_link_json` rejects the same input upfront.
    #[test]
    fn routed_json_cycle_with_selfloop_rejected() {
        let json = r#"{"nodes":[{"id":1},{"id":2}],"links":[{"source":1,"target":2},{"source":2,"target":1},{"source":1,"target":1}]}"#;
        let err = routed_from_node_link_json::<Node, (), i64>(json, node).unwrap_err();
        assert!(
            matches!(err, NodeLinkError::InvalidLink(LinkError::SelfLoop)),
            "expected SelfLoop, got {err:?}"
        );
    }

    /// A graph whose only defect is a self-loop classifies as Cyclic: pre-fix
    /// it was routed to petgraph and the self-loop silently accepted.
    #[test]
    fn routed_json_selfloop_only_graph_rejected() {
        let json = r#"{"nodes":[{"id":1},{"id":2}],"links":[{"source":1,"target":2},{"source":2,"target":2}]}"#;
        let err = routed_from_node_link_json::<Node, (), i64>(json, node).unwrap_err();
        assert!(
            matches!(err, NodeLinkError::InvalidLink(LinkError::SelfLoop)),
            "expected SelfLoop, got {err:?}"
        );
    }

    /// Duplicate links must be rejected on the petgraph branch too (pre-fix
    /// they became silent parallel petgraph edges).
    #[test]
    fn routed_json_cycle_with_duplicate_link_rejected() {
        let json = r#"{"nodes":[{"id":1},{"id":2}],"links":[{"source":1,"target":2},{"source":2,"target":1},{"source":1,"target":2}]}"#;
        let err = routed_from_node_link_json::<Node, (), i64>(json, node).unwrap_err();
        assert!(
            matches!(err, NodeLinkError::InvalidLink(LinkError::AlreadyExists)),
            "expected AlreadyExists, got {err:?}"
        );
    }

    /// The payload contract (payload id matches, no pre-filled adjacency) must
    /// hold on the petgraph branch too — pre-fix an invalid payload was
    /// silently stored (payload id 1001 for file id 1, no error).
    #[test]
    fn routed_json_cycle_with_invalid_payload_rejected() {
        let json = r#"{"nodes":[{"id":1,"label":"a"},{"id":2,"label":"b"}],"links":[{"source":1,"target":2},{"source":2,"target":1}]}"#;
        let err = routed_from_node_link_json::<Node, (), i64>(json, |id, label| {
            Node::new(id + 1000, label) // payload id != file id
        })
        .unwrap_err();
        assert!(
            matches!(err, NodeLinkError::InvalidPayload(_)),
            "expected InvalidPayload, got {err:?}"
        );
    }

    /// Same contract for nodes added on the fly: the documented escape hatch
    /// keeps tolerating the undeclared endpoint itself, but the payload built
    /// for it must still satisfy the contract.
    #[test]
    fn routed_json_cycle_with_invalid_payload_on_on_the_fly_node_rejected() {
        let json = r#"{"nodes":[{"id":1},{"id":2}],"links":[{"source":1,"target":2},{"source":2,"target":1},{"source":2,"target":99}]}"#;
        let err = routed_from_node_link_json::<Node, (), i64>(json, |id, label| {
            if id == 99 {
                Node::new(id + 1000, label)
            } else {
                Node::new(id, label)
            }
        })
        .unwrap_err();
        assert!(
            matches!(err, NodeLinkError::InvalidPayload(_)),
            "expected InvalidPayload, got {err:?}"
        );
    }
}

/// A payload whose `Debug` emits a **raw** control character must still be
/// exported as valid JSON (escaped `\n`), so the strict serde parser of
/// `from_node_link_json` accepts the round-trip. The previous chained
/// `replace` (only `"` and `\`) let raw control chars through, producing
/// JSON that serde_json rejects ("control character found while parsing a
/// string").
#[test]
fn node_link_json_escapes_raw_control_chars_in_debug() {
    use mirt_core::PayloadNode;

    #[derive(Clone)]
    struct RawCtl;
    impl std::fmt::Debug for RawCtl {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a\nb\t c") // raw control chars, on purpose
        }
    }

    type P = PayloadNode<RawCtl, i64>;
    let mut g: Graph<Multitree, P> = Graph::new();
    g.add_node(PayloadNode::new(1, RawCtl));
    g.add_node(PayloadNode::new(2, RawCtl));
    g.link(1, 2).expect("link ok");

    let json = g.to_node_link_json();
    assert!(json.contains("\\n"), "newline must be escaped: {json:?}");
    assert!(json.contains("\\t"), "tab must be escaped: {json:?}");
    let back: Graph<Multitree, P> =
        Graph::from_node_link_json(&json, |id, _label| PayloadNode::new(id, RawCtl))
            .expect("round-trip read of valid JSON");
    assert_eq!(back.all_ids(), g.all_ids());
}

// ─── Fail-closed: file ids outside the `Ix` range (review-io constat 1) ─────
//
// `IndexType::from_usize` saturates: an id beyond the `Ix` range used to be
// silently imported under a saturated id (e.g. 70000 -> 65535 with u16).
// These tests pin the fail-closed behavior: `IdOutOfRange` instead.

/// Node id beyond the `Ix` range is rejected, not saturated.
#[test]
fn node_link_json_node_id_out_of_ix_range_rejected() {
    type G16 = Graph<Multitree, Node<u16>, (), u16>;
    // u16 ids: 70000 > u16::MAX (65535) -> used to saturate to 65535 silently
    let json = r#"{"nodes":[{"id":70000}],"links":[]}"#;
    let err = G16::from_node_link_json(json, |id, label| Node::new(id, label)).unwrap_err();
    assert!(
        matches!(err, NodeLinkError::IdOutOfRange { file_id: 70000 }),
        "expected IdOutOfRange, got {err:?}"
    );

    // i64 ids: 2^63 does not fit -> used to saturate to i64::MAX silently
    let json = r#"{"nodes":[{"id":9223372036854775808}],"links":[]}"#;
    let err = Graph::<Multitree>::from_node_link_json(json, node).unwrap_err();
    assert!(
        matches!(
            err,
            NodeLinkError::IdOutOfRange {
                file_id: 9223372036854775808
            }
        ),
        "expected IdOutOfRange, got {err:?}"
    );

    // boundary: u16::MAX itself round-trips and stays accepted
    let json = r#"{"nodes":[{"id":65535}],"links":[]}"#;
    let g = G16::from_node_link_json(json, |id, label| Node::new(id, label))
        .expect("boundary id u16::MAX is representable");
    assert_eq!(g.all_ids(), vec![65535u16]);
}

/// Link endpoints beyond the `Ix` range are rejected too (source and target).
#[test]
fn node_link_json_link_endpoint_out_of_ix_range_rejected() {
    type G16 = Graph<Multitree, Node<u16>, (), u16>;
    let json = r#"{"nodes":[{"id":1}],"links":[{"source":1,"target":70000}]}"#;
    let err = G16::from_node_link_json(json, |id, label| Node::new(id, label)).unwrap_err();
    assert!(
        matches!(err, NodeLinkError::IdOutOfRange { file_id: 70000 }),
        "expected IdOutOfRange, got {err:?}"
    );
    let json = r#"{"nodes":[{"id":1},{"id":2}],"links":[{"source":70000,"target":1}]}"#;
    let err = G16::from_node_link_json(json, |id, label| Node::new(id, label)).unwrap_err();
    assert!(
        matches!(err, NodeLinkError::IdOutOfRange { file_id: 70000 }),
        "expected IdOutOfRange, got {err:?}"
    );
}

/// The auto-dispatched reader checks file ids on its classification path too
/// (ids are converted before `classify_structure`, not only in the builder).
#[test]
fn auto_json_id_out_of_range_rejected() {
    let json = r#"{"nodes":[{"id":70000}],"links":[]}"#;
    let err =
        auto_from_node_link_json::<Node<u16>, (), u16>(json, |id, label| Node::new(id, label))
            .unwrap_err();
    assert!(
        matches!(err, NodeLinkError::IdOutOfRange { file_id: 70000 }),
        "expected IdOutOfRange, got {err:?}"
    );
    // also when the out-of-range id only appears on a link (cyclic input
    // would take the witness branch without ever building a graph)
    let json = r#"{"nodes":[{"id":1},{"id":2}],"links":[{"source":1,"target":2},{"source":2,"target":70000}]}"#;
    let err =
        auto_from_node_link_json::<Node<u16>, (), u16>(json, |id, label| Node::new(id, label))
            .unwrap_err();
    assert!(
        matches!(err, NodeLinkError::IdOutOfRange { file_id: 70000 }),
        "expected IdOutOfRange, got {err:?}"
    );
}
