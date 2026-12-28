//! Integration test: mirt-core as a general-purpose constrained-multitree
//! library with a user-defined node payload and edge weights (no domain `Node`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::Multitree;
use mirt_core::model::{Graph, NodeData, NodeId};

#[derive(Debug, Clone, PartialEq)]
struct Task {
    id: NodeId,
    label: String,
    parents: Vec<NodeId>,
    children: Vec<NodeId>,
}

impl Task {
    fn new(id: NodeId, label: &str) -> Self {
        Task {
            id,
            label: label.to_string(),
            parents: Vec::new(),
            children: Vec::new(),
        }
    }
}

impl NodeData for Task {
    fn id(&self) -> NodeId {
        self.id
    }
    fn set_id(&mut self, id: NodeId) {
        self.id = id;
    }
    fn parents(&self) -> &[NodeId] {
        &self.parents
    }
    fn children(&self) -> &[NodeId] {
        &self.children
    }
    fn add_parent(&mut self, id: NodeId) {
        self.parents.push(id);
    }
    fn add_child(&mut self, id: NodeId) {
        self.children.push(id);
    }
    fn remove_parent(&mut self, id: NodeId) {
        self.parents.retain(|&p| p != id);
    }
    fn remove_child(&mut self, id: NodeId) {
        self.children.retain(|&c| c != id);
    }
    fn clear_links(&mut self) {
        self.parents.clear();
        self.children.clear();
    }
    fn label_hash<H: std::hash::Hasher>(&self, state: &mut H) {
        use std::hash::Hash;
        self.label.hash(state);
    }
}

#[test]
fn custom_payload_constrained_graph_end_to_end() {
    let mut g: Graph<Multitree, Task, f64> = Graph::new();
    for (id, label) in [(1, "root"), (2, "a"), (3, "b"), (4, "c")] {
        g.add_node(Task::new(id, label));
    }
    g.link_weighted(1, 2, 1.0).unwrap();
    g.link_weighted(1, 3, 4.0).unwrap();
    g.link_weighted(2, 4, 1.0).unwrap();
    // diamond under strict multitree is still rejected with a custom payload
    // (with `unchecked` feature, skip this link to keep the graph a valid multitree
    //  for the subsequent dominator/shortest-path assertions)
    #[cfg(not(feature = "unchecked"))]
    assert!(g.link(3, 4).is_err());

    // structure queries
    assert!(g.is_ancestor(1, 4));
    assert_eq!(g.lowest_common_ancestor(2, 3), Some(1));
    assert_eq!(g.edge_weight(1, 3), Some(&4.0));

    // shortest path over stored weights
    let sp = g.dijkstra(1, Some(4), |a, b| {
        g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY)
    });
    assert_eq!(sp.dist[&4], 2.0);
    assert_eq!(sp.path_to(1, 4), Some(vec![1, 2, 4]));

    // dominators
    let idom = g.immediate_dominators(1);
    assert_eq!(idom[&4], 2);
    assert!(g.dominates(1, 2, 4));
}
