//! Atomic, globally validated payload mutation.
//!
//! The update runs on a private candidate produced by an explicit deep-clone
//! callback. The stored payload is swapped only for the duration of validation,
//! and a drop guard restores the original on rejection or unwinding. Adjacency,
//! weights and the incremental closure are never touched. The callback must
//! return an independent value; a shallow `Clone` is not sufficient.

use super::{Graph, NodeData};
use crate::constraints::{Constraints, GlobalConstraints};
use crate::index::IndexType;
use crate::validation::ValidationError;

/// Error returned by [`Graph::update_payload`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PayloadUpdateError<Ix: IndexType = i64> {
    /// The requested storage key does not exist; the update closure was not run.
    #[error("node not found: {0}")]
    NodeNotFound(Ix),
    /// The candidate violates the storage-key contract or a global constraint.
    /// The original graph-owned state is left strictly unchanged when the
    /// `deep_clone` callback supplied to [`Graph::update_payload`] honors its
    /// independence contract.
    #[error("invalid node payload: {0}")]
    InvalidPayload(#[from] ValidationError<Ix>),
}

/// Restores the original payload unless the update is explicitly committed.
struct PayloadRollback<'a, C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> {
    graph: &'a mut Graph<C, N, E, Ix>,
    id: Ix,
    original: Option<N>,
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Drop for PayloadRollback<'_, C, N, E, Ix> {
    fn drop(&mut self) {
        if let Some(original) = self.original.take() {
            let rejected = self.graph.nodes.insert(self.id, original);
            debug_assert!(
                rejected.is_some(),
                "the candidate must be present while rolling back"
            );
        }
    }
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Apply `update` to the payload of node `id` as an atomic transaction.
    ///
    /// `deep_clone` is called once with the stored payload to create the
    /// private candidate. It must return an independent value: no mutable state
    /// may be shared with anything outside the returned candidate, including
    /// the source payload, other graph payloads, or external owners. It must
    /// not mutate the source or any external state. `Clone::clone` is suitable
    /// only when the payload's `Clone` implementation has these properties; a
    /// shallow clone of `Rc<RefCell<_>>`, `Rc<Cell<_>>` or `Arc<Mutex<_>>` does
    /// not. This independence is a semantic precondition that Rust cannot check.
    ///
    /// The `update` closure runs on that candidate. When `deep_clone` honors
    /// this contract, a panic or a rejected candidate cannot partially modify
    /// the stored payload. The candidate must keep the same [`NodeData::id`] as
    /// its storage key and the resulting graph must pass
    /// [`GlobalConstraints::check_payload_update`]. That hook defaults to
    /// [`Graph::validate_global`]; built-in constraints may instead use their
    /// documented fresh-closure validity certificate. On any error, nodes,
    /// adjacency, weights and the incremental closure are left strictly
    /// unchanged under this contract.
    ///
    /// A successful update touches only the payload: the reachability closure
    /// stays authoritative, unlike with [`Graph::get_mut`].
    /// [`NodeData::label_hash`] is an input to `wl_fingerprint` and to the
    /// labels of `canonical_form`; equality of a fingerprint or hash is not a
    /// proof of payload equality. A change to [`NodeData::is_date_node`] is
    /// accepted only when all global constraints still hold.
    ///
    /// # Errors
    ///
    /// Returns [`PayloadUpdateError::NodeNotFound`] without running `deep_clone`
    /// or `update` for an unknown id, or [`PayloadUpdateError::InvalidPayload`]
    /// when the candidate changes identity or violates structural/global
    /// validation.
    ///
    /// # Panics
    ///
    /// Panics from `deep_clone`, `update`, payload hooks or constraint
    /// implementations propagate. Provided `deep_clone` returns an independent
    /// value, the stored payload is not partially updated; if validation
    /// unwinds after the temporary swap, the drop guard restores the original.
    ///
    /// # Complexity
    ///
    /// The cost is calling `deep_clone` once, running `update`, and validating
    /// the candidate through [`GlobalConstraints::check_payload_update`].
    /// External constraints default to [`Graph::validate_global`]. Built-in
    /// constraints use their fresh-closure validity certificate, or full
    /// validation when the closure is stale. The closure itself is preserved
    /// and not rebuilt.
    pub fn update_payload(
        &mut self,
        id: Ix,
        deep_clone: impl FnOnce(&N) -> N,
        update: impl FnOnce(&mut N),
    ) -> Result<(), PayloadUpdateError<Ix>>
    where
        C: GlobalConstraints,
    {
        let Some(original) = self.nodes.get(&id) else {
            return Err(PayloadUpdateError::NodeNotFound(id));
        };
        let mut candidate = deep_clone(original);
        update(&mut candidate);

        if candidate.id() != id {
            return Err(ValidationError::NodeIdMismatch {
                key: id,
                id: candidate.id(),
            }
            .into());
        }

        let Some(original) = self.nodes.insert(id, candidate) else {
            // Defensive only: the key was present when the candidate was made.
            self.nodes.remove(&id);
            return Err(PayloadUpdateError::NodeNotFound(id));
        };
        let mut rollback = PayloadRollback {
            graph: self,
            id,
            original: Some(original),
        };

        let validation = C::check_payload_update(rollback.graph, id);
        match validation {
            Ok(()) => {
                drop(rollback.original.take());
                drop(rollback);
                Ok(())
            }
            Err(error) => {
                drop(rollback);
                Err(error.into())
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use super::*;
    use crate::constraints::Dag;
    use crate::model::{LinkError, Node};

    fn chain() -> Graph<Dag> {
        let mut g: Graph<Dag> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();
        g
    }

    fn assert_identity_rejection_preserves_state(fresh: bool) {
        let mut g = chain();
        if fresh {
            g.try_rebuild_closure().unwrap();
        }
        let before = g.clone();

        let result = g.update_payload(2, Clone::clone, |n| {
            n.set_id(99);
            n.name = "changed".to_string();
        });

        assert_eq!(
            result,
            Err(PayloadUpdateError::InvalidPayload(
                ValidationError::NodeIdMismatch { key: 2, id: 99 }
            ))
        );
        assert_eq!(g.closure_fresh(), fresh);
        assert!(g.state_eq(&before), "fresh={fresh}: full state changed");
    }

    #[test]
    fn rejection_preserves_fresh_closure_and_full_state() {
        assert_identity_rejection_preserves_state(true);
    }

    #[test]
    fn rejection_preserves_stale_closure_and_full_state() {
        assert_identity_rejection_preserves_state(false);
    }

    #[test]
    fn success_preserves_closure_maps() {
        let mut g = chain();
        g.try_rebuild_closure().unwrap();
        let desc = g.desc.clone();
        let anc = g.anc.clone();

        g.update_payload(2, Clone::clone, |n| n.name = "changed".to_string())
            .unwrap();

        assert_eq!(g.desc, desc);
        assert_eq!(g.anc, anc);
        assert!(g.closure_fresh());
    }

    #[test]
    fn success_on_stale_closure_validates_and_keeps_it_stale() {
        let mut g = chain();
        assert!(!g.closure_fresh());

        let result = g.update_payload(2, Clone::clone, |n| n.name = "changed".to_string());

        assert_eq!(result, Ok(()));
        assert_eq!(g.get(2).unwrap().name, "changed");
        assert!(!g.closure_fresh());
        assert_eq!(g.validate_global(), Ok(()));
    }

    #[test]
    fn stale_preexisting_incoherence_is_refused() {
        let mut g: Graph<Dag> = Graph::new();
        g.add_node(Node::new(1, "before"));
        g.add_node(Node::new(2, "second"));
        g.adj_mut_raw(1).unwrap().children.push(2);
        g.adj_mut_raw(2).unwrap().parents.push(1);
        let before = g.clone();

        let result = g.update_payload(1, Clone::clone, |n| n.name = "after".to_string());

        assert_eq!(
            result,
            Err(PayloadUpdateError::InvalidPayload(
                ValidationError::MissingWeight { from: 1, to: 2 }
            ))
        );
        assert!(g.state_eq(&before));
    }

    #[derive(Clone, Copy, Debug, Default)]
    struct PanicGlobal;

    impl Constraints for PanicGlobal {
        fn check_link<G: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
            g: &Graph<G, N, E, Ix>,
            origin: Ix,
            dest: Ix,
        ) -> Result<(), LinkError<Ix>> {
            Dag::check_link(g, origin, dest)
        }
    }

    impl GlobalConstraints for PanicGlobal {
        fn check_global<G: GlobalConstraints, N: NodeData<Ix>, E, Ix: IndexType>(
            _g: &Graph<G, N, E, Ix>,
        ) -> Result<(), ValidationError<Ix>> {
            panic!("intentional validation panic");
        }
    }

    #[test]
    fn validation_panic_restores_full_state() {
        let mut g: Graph<PanicGlobal> = Graph::new();
        g.add_node(Node::new(1, "before"));
        let before = g.clone();

        let result = catch_unwind(AssertUnwindSafe(|| {
            let _ = g.update_payload(1, Clone::clone, |n| n.name = "after".to_string());
        }));

        assert!(result.is_err());
        assert!(g.state_eq(&before), "validation panic changed the graph");
    }
}
