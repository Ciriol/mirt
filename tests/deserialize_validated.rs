//! Public regression tests for [`Graph::deserialize_validated`].
//!
//! The custom constraint deliberately accepts every link while rejecting one
//! node id only in `check_global`: this separates whole-graph validation from
//! the per-link checks performed by the existing `Deserialize` implementation.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::{
    Constraints, GlobalConstraints, Graph, IndexType, LinkError, Node, NodeData, ValidationError,
};

#[derive(Debug, Clone, Copy, Default)]
struct ForbidThirteen;

impl Constraints for ForbidThirteen {
    fn check_link<G: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
        _graph: &Graph<G, N, E, Ix>,
        _origin: Ix,
        _dest: Ix,
    ) -> Result<(), LinkError<Ix>> {
        Ok(())
    }
}

impl GlobalConstraints for ForbidThirteen {
    fn check_global<G: GlobalConstraints, N: NodeData<Ix>, E, Ix: IndexType>(
        graph: &Graph<G, N, E, Ix>,
    ) -> Result<(), ValidationError<Ix>> {
        let forbidden = Ix::from_usize(13);
        if graph.nodes().contains_key(&forbidden) {
            Err(ValidationError::DomainRule {
                rule: "node id 13 is forbidden",
                node: forbidden,
            })
        } else {
            Ok(())
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct LinkOnly;

impl Constraints for LinkOnly {
    fn check_link<G: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
        _graph: &Graph<G, N, E, Ix>,
        _origin: Ix,
        _dest: Ix,
    ) -> Result<(), LinkError<Ix>> {
        Ok(())
    }
}

fn graph_with_node(id: i64) -> Graph<ForbidThirteen> {
    let mut graph = Graph::new();
    graph.add_node(Node::new(id, format!("node-{id}")));
    graph
}

fn deserialize_validated(json: &str) -> Result<Graph<ForbidThirteen>, serde_json::Error> {
    let mut deserializer = serde_json::Deserializer::from_str(json);
    Graph::deserialize_validated(&mut deserializer)
}

#[test]
fn custom_global_rule_is_not_run_by_plain_deserialize_but_is_by_helper() {
    let json = serde_json::to_string(&graph_with_node(13)).unwrap();

    // Current behavior is pinned explicitly: the existing Deserialize path
    // remains available and does not acquire a GlobalConstraints bound.
    let plain: Graph<ForbidThirteen> = serde_json::from_str(&json).unwrap();
    assert!(plain.nodes().contains_key(&13));

    let error = match deserialize_validated(&json) {
        Ok(_) => panic!("deserialize_validated accepted a forbidden custom-global node"),
        Err(error) => error,
    };
    let message = error.to_string();
    assert!(
        message.contains("domain rule violated: node id 13 is forbidden (node 13)"),
        "unexpected error: {message}"
    );
}

#[test]
fn plain_deserialize_still_supports_constraints_without_global_constraints() {
    let mut original: Graph<LinkOnly> = Graph::new();
    original.add_node(Node::new(13, "thirteen"));
    let json = serde_json::to_string(&original).unwrap();

    let decoded: Graph<LinkOnly> = serde_json::from_str(&json).unwrap();
    assert!(decoded == original);
}

#[test]
fn valid_graph_round_trips_through_deserialize_validated() {
    let mut original = graph_with_node(12);
    original.add_node(Node::new(14, "node-14"));
    original.link(12, 14).unwrap();
    let json = serde_json::to_string(&original).unwrap();

    let decoded = deserialize_validated(&json).unwrap();
    assert!(decoded == original);
    assert_eq!(decoded.children(12), &[14]);
    assert_eq!(decoded.parents(14), &[12]);
}
