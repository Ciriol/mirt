//! Public contract tests for atomic, validated payload updates.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::panic::{AssertUnwindSafe, catch_unwind};

use mirt_core::{
    Constraints, Dag, DateRooted, GlobalConstraints, Graph, IndexType, LinkError, Multitree, Node,
    NodeData, PayloadUpdateError, ValidationError,
};

#[test]
fn identity_change_is_refused_and_rolls_back_all_fields() {
    let mut g: Graph<Dag> = Graph::new();
    g.add_node(Node::new(1, "before"));
    let before = g.clone();

    let result = g.update_payload(1, Clone::clone, |n| {
        n.set_id(99);
        n.name = "after".to_string();
    });

    assert_eq!(
        result,
        Err(PayloadUpdateError::InvalidPayload(
            ValidationError::NodeIdMismatch { key: 1, id: 99 }
        ))
    );
    assert_eq!(g, before, "the whole candidate must be rolled back");
    assert_eq!(g.validate_global(), Ok(()));
}

#[test]
fn date_rooted_violation_is_refused_and_rolls_back() {
    let mut g: Graph<DateRooted<Dag>> = Graph::new();
    g.add_node(Node::new(1, "root"));
    g.add_node(Node::new(2, "task"));
    g.link(1, 2).unwrap();
    g.try_rebuild_closure().unwrap();
    let before = g.clone();

    let result = g.update_payload(2, Clone::clone, |n| n.name = "2026-01-15".to_string());

    assert_eq!(
        result,
        Err(PayloadUpdateError::InvalidPayload(
            ValidationError::DomainRule {
                rule: "date node stays rooted (no parents)",
                node: 2,
            }
        ))
    );
    assert_eq!(g, before, "the rejected date rename must be rolled back");
    assert_eq!(g.validate_global(), Ok(()));
}

#[derive(Clone, Debug, PartialEq)]
struct FlagPayload {
    id: i64,
    flagged: bool,
}

impl NodeData<i64> for FlagPayload {
    fn id(&self) -> i64 {
        self.id
    }

    fn set_id(&mut self, id: i64) {
        self.id = id;
    }

    fn is_date_node(&self) -> bool {
        self.flagged
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct NoFlaggedPayload;

impl Constraints for NoFlaggedPayload {
    fn check_link<G: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
        g: &Graph<G, N, E, Ix>,
        origin: Ix,
        dest: Ix,
    ) -> Result<(), LinkError<Ix>> {
        Dag::check_link(g, origin, dest)
    }
}

impl GlobalConstraints for NoFlaggedPayload {
    fn check_global<G: GlobalConstraints, N: NodeData<Ix>, E, Ix: IndexType>(
        g: &Graph<G, N, E, Ix>,
    ) -> Result<(), ValidationError<Ix>> {
        for &id in &g.all_ids() {
            if g.get(id).is_some_and(|n| n.is_date_node()) {
                return Err(ValidationError::DomainRule {
                    rule: "flagged payloads are forbidden",
                    node: id,
                });
            }
        }
        Ok(())
    }
}

#[test]
fn external_global_constraint_is_enforced_atomically() {
    let mut g: Graph<NoFlaggedPayload, FlagPayload> = Graph::new();
    g.add_node(FlagPayload {
        id: 1,
        flagged: false,
    });
    g.try_rebuild_closure().unwrap();
    let before = g.clone();

    let result = g.update_payload(1, Clone::clone, |n| n.flagged = true);

    assert_eq!(
        result,
        Err(PayloadUpdateError::InvalidPayload(
            ValidationError::DomainRule {
                rule: "flagged payloads are forbidden",
                node: 1,
            }
        ))
    );
    assert_eq!(g, before, "a custom-rule rejection must be atomic");
    assert_eq!(g.validate_global(), Ok(()));
}

#[test]
fn wrapped_external_constraint_is_not_bypassed_on_fresh_closure() {
    let mut g: Graph<DateRooted<NoFlaggedPayload>, FlagPayload> = Graph::new();
    g.add_node(FlagPayload {
        id: 1,
        flagged: false,
    });
    g.try_rebuild_closure().unwrap();
    let before = g.clone();

    let result = g.update_payload(1, Clone::clone, |n| n.flagged = true);

    assert_eq!(
        result,
        Err(PayloadUpdateError::InvalidPayload(
            ValidationError::DomainRule {
                rule: "flagged payloads are forbidden",
                node: 1,
            }
        ))
    );
    assert_eq!(g, before, "the wrapper must not bypass external rules");
}

#[test]
fn panic_during_update_leaves_graph_unchanged() {
    let mut g: Graph<Dag> = Graph::new();
    g.add_node(Node::new(1, "before"));
    let before = g.clone();

    let result = catch_unwind(AssertUnwindSafe(|| {
        let _ = g.update_payload(1, Clone::clone, |n| {
            n.name = "partial".to_string();
            panic!("intentional test panic");
        });
    }));

    assert!(result.is_err());
    assert_eq!(g, before, "a panicking closure must not partially commit");
}

#[test]
fn unknown_id_does_not_run_closure() {
    let mut g: Graph<Dag> = Graph::new();
    g.add_node(Node::new(1, "before"));
    let before = g.clone();
    let mut clone_called = false;
    let mut called = false;

    let result = g.update_payload(
        99,
        |_| {
            clone_called = true;
            Node::new(0, "unused")
        },
        |_| called = true,
    );

    assert_eq!(result, Err(PayloadUpdateError::NodeNotFound(99)));
    assert!(
        !clone_called,
        "the deep clone must not run for an unknown id"
    );
    assert!(!called, "the closure must not run for an unknown id");
    assert_eq!(g, before);
}

#[test]
fn valid_label_update_still_changes_wl_fingerprint() {
    let mut g: Graph<Multitree> = Graph::new();
    g.add_node(Node::new(1, "a"));
    g.add_node(Node::new(2, "b"));
    g.link(1, 2).unwrap();
    let before = g.wl_fingerprint();

    g.update_payload(1, Clone::clone, |n| n.name = "z".to_string())
        .expect("valid label update");

    assert_ne!(g.wl_fingerprint(), before);
    assert_eq!(g.validate_global(), Ok(()));
}

#[test]
fn root_may_become_a_date_node() {
    let mut g: Graph<DateRooted<Multitree>> = Graph::new();
    g.add_node(Node::new(1, "task"));
    g.add_node(Node::new(2, "child"));
    g.link(1, 2).unwrap();
    g.try_rebuild_closure().unwrap();

    g.update_payload(1, Clone::clone, |n| n.name = "2026-01-15".to_string())
        .expect("a root date node satisfies DateRooted");

    assert_eq!(g.get(1).unwrap().name, "2026-01-15");
    assert_eq!(g.validate_global(), Ok(()));
}

#[test]
fn nested_date_rooted_delegation_rejects_atomically() {
    type Nested = DateRooted<DateRooted<Dag>>;

    let mut g: Graph<Nested> = Graph::new();
    g.add_node(Node::new(1, "root"));
    g.add_node(Node::new(2, "task"));
    g.link(1, 2).unwrap();
    g.try_rebuild_closure().unwrap();
    let before = g.clone();

    let result = g.update_payload(2, Clone::clone, |n| n.name = "2026-01-15".to_string());

    assert_eq!(
        result,
        Err(PayloadUpdateError::InvalidPayload(
            ValidationError::DomainRule {
                rule: "date node stays rooted (no parents)",
                node: 2,
            }
        ))
    );
    assert_eq!(g, before, "nested wrappers must terminate and roll back");
    assert_eq!(g.validate_global(), Ok(()));
}
