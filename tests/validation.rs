//! Integration tests for `Graph::validate_global` (phase 1 of the builder /
//! global-validation plan): public API only. Incoherent graphs are built
//! through the documented `get_mut` bypass — the same way they arise in
//! practice (hand edits, unvalidated imports). Most tests are
//! feature-independent; only the property test that relies on `link()`
//! rejections is gated on `not(unchecked)`.

#![allow(clippy::unwrap_used)]

use mirt_core::{Dag, DateRooted, Graph, Multitree, Node, NodeData, ValidationError};

/// Minimal generic payload: proves `validate_global` is not `Node`-specific.
#[derive(Clone, Debug, PartialEq)]
struct Payload {
    id: i64,
    parents: Vec<i64>,
    children: Vec<i64>,
}

impl Payload {
    fn new(id: i64) -> Self {
        Payload {
            id,
            parents: Vec::new(),
            children: Vec::new(),
        }
    }
}

impl NodeData<i64> for Payload {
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

fn dag_with(ids: &[i64]) -> Graph<Dag> {
    let mut g: Graph<Dag> = Graph::new();
    for &id in ids {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g
}

#[test]
fn healthy_graphs_pass() {
    // Multitree.
    let mut g: Graph<Multitree> = Graph::new();
    for id in 1..=4 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.link(1, 3).unwrap();
    g.link(2, 4).unwrap();
    assert_eq!(g.validate_global(), Ok(()));

    // Dag with a diamond (allowed under Dag).
    let mut d = dag_with(&[1, 2, 3, 4]);
    d.link(1, 2).unwrap();
    d.link(1, 3).unwrap();
    d.link(2, 4).unwrap();
    d.link(3, 4).unwrap();
    assert_eq!(d.validate_global(), Ok(()));

    // Weighted graph.
    let mut w: Graph<Dag, Node, f64> = Graph::new();
    w.add_node(Node::new(1, "n1"));
    w.add_node(Node::new(2, "n2"));
    w.link_weighted(1, 2, 2.5).unwrap();
    assert_eq!(w.validate_global(), Ok(()));

    // Generic payload.
    let mut p: Graph<Multitree, Payload> = Graph::new();
    p.add_node(Payload::new(1));
    p.add_node(Payload::new(2));
    p.link(1, 2).unwrap();
    assert_eq!(p.validate_global(), Ok(()));

    // Empty graph.
    let e: Graph<Multitree> = Graph::new();
    assert_eq!(e.validate_global(), Ok(()));
}

#[test]
fn error_variants_are_structured() {
    // NodeIdMismatch.
    let mut g = dag_with(&[1, 2]);
    g.link(1, 2).unwrap();
    g.get_mut(1).unwrap().set_id(99);
    assert!(matches!(
        g.validate_global(),
        Err(ValidationError::NodeIdMismatch { key: 1, id: 99 })
    ));

    // SelfLoop.
    let mut g = dag_with(&[1]);
    g.get_mut(1).unwrap().add_child(1);
    assert!(matches!(
        g.validate_global(),
        Err(ValidationError::SelfLoop(1))
    ));

    // DuplicateLink.
    let mut g = dag_with(&[1, 2]);
    g.link(1, 2).unwrap();
    g.get_mut(1).unwrap().add_child(2);
    assert!(matches!(
        g.validate_global(),
        Err(ValidationError::DuplicateLink { from: 1, to: 2 })
    ));

    // DanglingLink.
    let mut g = dag_with(&[1]);
    g.get_mut(1).unwrap().add_child(99);
    assert!(matches!(
        g.validate_global(),
        Err(ValidationError::DanglingLink { from: 1, to: 99 })
    ));

    // AsymmetricLink, both directions.
    let mut g = dag_with(&[1, 2]);
    g.get_mut(1).unwrap().add_child(2);
    assert!(matches!(
        g.validate_global(),
        Err(ValidationError::AsymmetricLink { from: 1, to: 2 })
    ));
    let mut g = dag_with(&[1, 2]);
    g.get_mut(2).unwrap().add_parent(1);
    assert!(matches!(
        g.validate_global(),
        Err(ValidationError::AsymmetricLink { from: 1, to: 2 })
    ));

    // OrphanWeight (link removed from both adjacency sides, weight left).
    let mut g: Graph<Dag, Node, f64> = Graph::new();
    g.add_node(Node::new(1, "n1"));
    g.add_node(Node::new(2, "n2"));
    g.link_weighted(1, 2, 1.0).unwrap();
    g.get_mut(1).unwrap().remove_child(2);
    g.get_mut(2).unwrap().remove_parent(1);
    assert!(matches!(
        g.validate_global(),
        Err(ValidationError::OrphanWeight { from: 1, to: 2 })
    ));
}

#[test]
fn cycles_are_reported_with_witness() {
    // Plain 3-cycle closed through the bypass.
    let mut g = dag_with(&[1, 2, 3]);
    g.link(1, 2).unwrap();
    g.link(2, 3).unwrap();
    g.get_mut(3).unwrap().add_child(1);
    g.get_mut(1).unwrap().add_parent(3);
    match g.validate_global() {
        Err(ValidationError::Cycle { witness }) => {
            assert!([1, 2, 3].contains(&witness), "witness {witness}")
        }
        other => panic!("expected Cycle, got {other:?}"),
    }

    // Rootless 2-cycle in a disconnected component (node 1 stays isolated).
    let mut g = dag_with(&[1, 2, 3]);
    g.get_mut(2).unwrap().add_child(3);
    g.get_mut(3).unwrap().add_parent(2);
    g.get_mut(3).unwrap().add_child(2);
    g.get_mut(2).unwrap().add_parent(3);
    match g.validate_global() {
        Err(ValidationError::Cycle { witness }) => {
            assert!([2, 3].contains(&witness), "witness {witness}")
        }
        other => panic!("expected Cycle, got {other:?}"),
    }
}

#[test]
fn diamond_is_reported_with_witness_under_multitree_only() {
    // Diamond 1 -> 2 -> 4 / 1 -> 3 -> 4 closed through the bypass
    // (link() would reject it under Multitree).
    let mut g: Graph<Multitree> = Graph::new();
    for id in 1..=4 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.link(1, 3).unwrap();
    g.get_mut(2).unwrap().add_child(4);
    g.get_mut(4).unwrap().add_parent(2);
    g.get_mut(3).unwrap().add_child(4);
    g.get_mut(4).unwrap().add_parent(3);
    assert!(matches!(
        g.validate_global(),
        Err(ValidationError::Diamond { from: 1, to: 4 })
    ));

    // The same shape is valid under Dag (built through public link()).
    let mut d = dag_with(&[1, 2, 3, 4]);
    d.link(1, 2).unwrap();
    d.link(1, 3).unwrap();
    d.link(2, 4).unwrap();
    d.link(3, 4).unwrap();
    assert_eq!(d.validate_global(), Ok(()));
}

#[test]
fn date_rooted_domain_rule_is_checked() {
    // Healthy: the date node stays a root.
    let mut g: Graph<DateRooted<Multitree>> = Graph::new();
    g.add_node(Node::new(1, "2026-01-15"));
    g.add_node(Node::new(2, "task"));
    g.link(1, 2).unwrap();
    assert_eq!(g.validate_global(), Ok(()));

    // Violation: the date node receives a parent through the bypass.
    let mut g: Graph<DateRooted<Multitree>> = Graph::new();
    g.add_node(Node::new(1, "2026-01-15"));
    g.add_node(Node::new(2, "task"));
    g.get_mut(2).unwrap().add_child(1);
    g.get_mut(1).unwrap().add_parent(2);
    assert!(matches!(
        g.validate_global(),
        Err(ValidationError::DomainRule { node: 1, .. })
    ));

    // Delegation: a diamond under DateRooted<Multitree> is still reported
    // (the wrapped constraint set is consulted first).
    let mut g: Graph<DateRooted<Multitree>> = Graph::new();
    for id in 1..=4 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.link(1, 3).unwrap();
    g.get_mut(2).unwrap().add_child(4);
    g.get_mut(4).unwrap().add_parent(2);
    g.get_mut(3).unwrap().add_child(4);
    g.get_mut(4).unwrap().add_parent(3);
    assert!(matches!(
        g.validate_global(),
        Err(ValidationError::Diamond { .. })
    ));
}

#[test]
fn deep_graph_validates_without_stack_overflow() {
    const N: i64 = 100_000;
    // Built as JSON: integer-keyed maps cannot be *serialized*, but string
    // keys deserialize fine — this also covers the unvalidated-import path.
    // The graph is a chain 1 -> 2 -> ... -> N under Multitree, so
    // validate_global exercises the iterative cycle AND diamond DFS at
    // depth N.
    let mut json = String::from("{\"nodes\":");
    json.push('{');
    for id in 1..=N {
        if id > 1 {
            json.push(',');
        }
        let parents = if id > 1 {
            format!("[{}]", id - 1)
        } else {
            "[]".to_string()
        };
        let children = if id < N {
            format!("[{}]", id + 1)
        } else {
            "[]".to_string()
        };
        json.push_str(&format!(
            "\"{id}\":{{\"id\":{id},\"name\":\"n{id}\",\"alias\":null,\"created\":0,\"completed\":null,\"parents\":{parents},\"children\":{children}}}"
        ));
    }
    json.push_str("},\"weights\":{}}");
    let g: Graph<Multitree> = serde_json::from_str(&json).unwrap();
    assert_eq!(g.validate_global(), Ok(()));
}

/// Property: every graph built through validated public ops satisfies
/// `validate_global`, in agreement with `check_invariants`. Gated on
/// `not(unchecked)`: under the `unchecked` feature `link()` accepts
/// everything, so random sequences are not expected to stay valid.
#[cfg(not(feature = "unchecked"))]
#[test]
fn random_valid_constructions_pass_validate_global() {
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }
    }
    let mut rng = Rng(0x9E3779B97F4A7C15);
    let mut g: Graph<Multitree> = Graph::new();
    let mut next_id: i64 = 1;
    for _ in 0..300 {
        match rng.next() % 3 {
            0 => {
                g.add_node(Node::new(next_id, format!("n{next_id}")));
                next_id += 1;
            }
            _ => {
                let max = next_id - 1;
                if max >= 1 {
                    let a = (rng.next() % max as u64) as i64 + 1;
                    let b = (rng.next() % max as u64) as i64 + 1;
                    let _ = g.link(a, b); // rejections (cycle/diamond) are fine
                }
            }
        }
        assert!(
            g.validate_global().is_ok(),
            "validated op sequence broke global validation"
        );
        assert_eq!(
            g.validate_global().is_ok(),
            g.check_invariants().is_empty(),
            "validate_global and check_invariants disagree"
        );
    }
}

#[cfg(not(feature = "unchecked"))]
#[test]
fn corrupted_graphs_are_rejected_by_both_audits() {
    let mut g: Graph<Multitree> = Graph::new();
    for id in 1..=3 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.link(2, 3).unwrap();
    // Dangling reference through the bypass: both audits must reject.
    g.get_mut(3).unwrap().add_child(99);
    assert!(!g.check_invariants().is_empty());
    assert!(g.validate_global().is_err());
}
