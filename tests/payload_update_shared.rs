//! Regression tests for explicit deep cloning in `update_payload`.
//!
//! Callback independence is a semantic contract. These tests use only an
//! allocating deep copy; a shallow callback is unsupported and is not pinned
//! as valid behavior.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use mirt_core::{
    Constraints, Dag, GlobalConstraints, Graph, IndexType, LinkError, NodeData, PayloadUpdateError,
    ValidationError,
};

/// A payload with interior mutability and deliberately no `Clone` impl.
/// The external `Rc` handle lets each test observe the original allocation.
#[derive(Debug)]
struct SharedPayload {
    id: i64,
    state: Rc<RefCell<i32>>,
}

impl SharedPayload {
    fn new(id: i64, state: &Rc<RefCell<i32>>) -> Self {
        Self {
            id,
            state: Rc::clone(state),
        }
    }
}

impl NodeData<i64> for SharedPayload {
    fn id(&self) -> i64 {
        self.id
    }

    fn set_id(&mut self, id: i64) {
        self.id = id;
    }

    fn is_date_node(&self) -> bool {
        // 1 triggers validation rejection; 99 triggers validation panic.
        let value = *self.state.borrow();
        if value == 99 {
            panic!("intentional payload hook panic");
        }
        value == 1
    }
}

/// An explicitly deep copy: the candidate gets a new allocation and never
/// shares the source's `RefCell` state.
fn deep_clone(payload: &SharedPayload) -> SharedPayload {
    SharedPayload {
        id: payload.id,
        state: Rc::new(RefCell::new(*payload.state.borrow())),
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct RejectDatePayload;

impl Constraints for RejectDatePayload {
    fn check_link<G: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
        g: &Graph<G, N, E, Ix>,
        origin: Ix,
        dest: Ix,
    ) -> Result<(), LinkError<Ix>> {
        Dag::check_link(g, origin, dest)
    }
}

impl GlobalConstraints for RejectDatePayload {
    fn check_global<G: GlobalConstraints, N: NodeData<Ix>, E, Ix: IndexType>(
        g: &Graph<G, N, E, Ix>,
    ) -> Result<(), ValidationError<Ix>> {
        for &id in &g.all_ids() {
            if g.get(id).is_some_and(|node| node.is_date_node()) {
                return Err(ValidationError::DomainRule {
                    rule: "date payload forbidden",
                    node: id,
                });
            }
        }
        Ok(())
    }
}

fn stored_payload<C: Constraints>(graph: &Graph<C, SharedPayload>) -> &SharedPayload {
    match graph.get(1) {
        Some(payload) => payload,
        None => panic!("node 1 must exist"),
    }
}

fn assert_original_payload<C: Constraints>(
    graph: &Graph<C, SharedPayload>,
    external_state: &Rc<RefCell<i32>>,
) {
    assert_eq!(*external_state.borrow(), 0);
    let stored = stored_payload(graph);
    assert_eq!(stored.id, 1);
    assert_eq!(*stored.state.borrow(), 0);
}

#[test]
fn identity_rejection_preserves_shared_state_with_explicit_deep_clone() {
    let state = Rc::new(RefCell::new(0));
    let mut graph: Graph<Dag, SharedPayload> = Graph::new();
    graph.add_node(SharedPayload::new(1, &state));

    let result = graph.update_payload(1, deep_clone, |node| {
        *node.state.borrow_mut() = 42;
        node.set_id(99);
    });

    assert_eq!(
        result,
        Err(PayloadUpdateError::InvalidPayload(
            ValidationError::NodeIdMismatch { key: 1, id: 99 }
        ))
    );
    assert_original_payload(&graph, &state);
    assert_eq!(graph.validate_global(), Ok(()));
}

#[test]
fn validation_rejection_preserves_shared_state_with_explicit_deep_clone() {
    let state = Rc::new(RefCell::new(0));
    let mut graph: Graph<RejectDatePayload, SharedPayload> = Graph::new();
    graph.add_node(SharedPayload::new(1, &state));
    assert_eq!(graph.validate_global(), Ok(()));

    let result = graph.update_payload(1, deep_clone, |node| {
        *node.state.borrow_mut() = 1;
    });

    assert_eq!(
        result,
        Err(PayloadUpdateError::InvalidPayload(
            ValidationError::DomainRule {
                rule: "date payload forbidden",
                node: 1,
            }
        ))
    );
    assert_original_payload(&graph, &state);
    assert_eq!(graph.validate_global(), Ok(()));
}

#[test]
fn deep_clone_panic_preserves_shared_state_and_skips_update() {
    let state = Rc::new(RefCell::new(0));
    let mut graph: Graph<Dag, SharedPayload> = Graph::new();
    graph.add_node(SharedPayload::new(1, &state));
    let mut update_called = false;

    let result = catch_unwind(AssertUnwindSafe(|| {
        let _ = graph.update_payload(
            1,
            |_| -> SharedPayload { panic!("intentional deep clone panic") },
            |_| update_called = true,
        );
    }));

    assert!(result.is_err());
    assert!(!update_called, "update must not run after a clone panic");
    assert_original_payload(&graph, &state);
    assert_eq!(graph.validate_global(), Ok(()));
}

#[test]
fn update_panic_preserves_shared_state_with_explicit_deep_clone() {
    let state = Rc::new(RefCell::new(0));
    let mut graph: Graph<Dag, SharedPayload> = Graph::new();
    graph.add_node(SharedPayload::new(1, &state));

    let result = catch_unwind(AssertUnwindSafe(|| {
        let _ = graph.update_payload(1, deep_clone, |node| {
            *node.state.borrow_mut() = 42;
            panic!("intentional update panic");
        });
    }));

    assert!(result.is_err());
    assert_original_payload(&graph, &state);
    assert_eq!(graph.validate_global(), Ok(()));
}

#[test]
fn validation_panic_preserves_shared_state_with_explicit_deep_clone() {
    let state = Rc::new(RefCell::new(0));
    let mut graph: Graph<RejectDatePayload, SharedPayload> = Graph::new();
    graph.add_node(SharedPayload::new(1, &state));
    assert_eq!(graph.validate_global(), Ok(()));

    let result = catch_unwind(AssertUnwindSafe(|| {
        let _ = graph.update_payload(1, deep_clone, |node| {
            *node.state.borrow_mut() = 99;
        });
    }));

    assert!(result.is_err());
    assert_original_payload(&graph, &state);
    assert_eq!(graph.validate_global(), Ok(()));
}

#[test]
fn successful_update_supports_non_clone_payload_with_explicit_deep_clone() {
    let state = Rc::new(RefCell::new(0));
    let mut graph: Graph<Dag, SharedPayload> = Graph::new();
    graph.add_node(SharedPayload::new(1, &state));

    let result = graph.update_payload(1, deep_clone, |node| {
        *node.state.borrow_mut() = 7;
    });

    assert_eq!(result, Ok(()));
    assert_eq!(*state.borrow(), 0, "the old allocation is not mutated");
    assert_eq!(*stored_payload(&graph).state.borrow(), 7);
    assert_eq!(graph.validate_global(), Ok(()));
}
