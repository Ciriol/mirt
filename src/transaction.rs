//! Atomic multi-operation transactions on [`Graph`] (phase 3 of the builder /
//! global-validation plan), MVP clone-on-write.
//!
//! [`Graph::transaction`] hands out a [`GraphTransaction`] that works on a
//! **private clone** of the graph: every operation (`add_node`, `link`,
//! `link_weighted`, `unlink`, `remove_node`) is applied and validated on the
//! working copy only. [`GraphTransaction::commit`] assigns the working copy
//! back to the original; [`GraphTransaction::rollback`] (or any error, or
//! simply dropping the transaction) leaves the original **strictly
//! unchanged** — nodes, weights, adjacency *and* incremental closure
//! (`desc`/`anc`/`closure_valid`).
//!
//! This formalizes the pattern already proven by [`Graph::meld`], with the
//! clone cost assumed and measured (`benches/bench.rs`, prefix
//! `transaction:`). The optimized in-place journal is **reported** (plan
//! phase 3): only implement it after measurements justify the complexity.
//!
//! [`GraphTransaction::commit_with`] runs a final custom validator (e.g.
//! [`Graph::validate_global`]) on the working copy before committing —
//! fail-closed: a rejected commit leaves the original unchanged.

use crate::constraints::{Constraints, Multitree};
use crate::index::IndexType;
use crate::model::{Graph, LinkError, Node, NodeData};
use crate::validation::ValidationError;

/// Error returned by the fallible parts of [`GraphTransaction`].
///
/// Operation errors on the working copy (`link`, `unlink`, `remove_node`)
/// are returned directly as [`LinkError`], exactly like the corresponding
/// [`Graph`] methods; this enum covers what `Graph` cannot express.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TxError<Ix: IndexType = i64> {
    /// A node id was declared twice in the transaction. Transactions refuse
    /// what [`Graph::add_node`] replaces silently.
    #[error("duplicate node id {0} in transaction")]
    DuplicateNodeId(Ix),
    /// A payload presented for insertion violates the insertion contract
    /// (mismatched id or pre-filled adjacency); the transaction is aborted
    /// and the original graph is unchanged.
    #[error("invalid node payload: {0}")]
    InvalidNode(#[source] ValidationError<Ix>),
    /// The final validator rejected the working copy at commit time; the
    /// original graph is unchanged.
    #[error("transaction commit rejected: {0}")]
    CommitRejected(#[source] ValidationError<Ix>),
}

/// An atomic multi-operation transaction on a [`Graph`], MVP clone-on-write.
///
/// Created by [`Graph::transaction`]; see the module documentation for the
/// atomicity guarantees. The working copy is private until
/// [`GraphTransaction::commit`].
pub struct GraphTransaction<'a, C: Constraints = Multitree, N = Node, E = (), Ix: IndexType = i64> {
    original: &'a mut Graph<C, N, E, Ix>,
    working: Graph<C, N, E, Ix>,
}

impl<'a, C: Constraints, N: NodeData<Ix> + std::fmt::Debug, E: std::fmt::Debug, Ix: IndexType>
    std::fmt::Debug for GraphTransaction<'a, C, N, E, Ix>
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GraphTransaction")
            .field("working", &self.working)
            .finish_non_exhaustive()
    }
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Start an atomic transaction on this graph (MVP clone-on-write): the
    /// operations are applied to a private clone and only [`commit`](GraphTransaction::commit)
    /// writes back. On any error, rollback or drop, `self` is strictly
    /// unchanged (including the incremental closure).
    ///
    /// Requires `N: Clone` and `E: Clone` for the working copy.
    pub fn transaction(&mut self) -> GraphTransaction<'_, C, N, E, Ix>
    where
        N: Clone,
        E: Clone,
    {
        let working = self.clone();
        GraphTransaction {
            original: self,
            working,
        }
    }
}

impl<'a, C: Constraints, N: NodeData<Ix> + Clone, E: Clone, Ix: IndexType>
    GraphTransaction<'a, C, N, E, Ix>
{
    /// Read access to the working copy (e.g. to inspect state mid-transaction
    /// or inside a [`GraphTransaction::commit_with`] validator).
    pub fn graph(&self) -> &Graph<C, N, E, Ix> {
        &self.working
    }

    /// Add a node to the working copy. Unlike [`Graph::add_node`], a duplicate
    /// id is **refused** (fail-fast) instead of silently replaced, and the
    /// payload must satisfy the insertion contract (no pre-filled adjacency:
    /// adjacency is built through the validated link operations only).
    ///
    /// # Errors
    /// [`TxError::DuplicateNodeId`] if the id already exists in the working
    /// copy, [`TxError::InvalidNode`] if the payload carries pre-filled
    /// adjacency.
    pub fn add_node(&mut self, node: N) -> Result<&mut Self, TxError<Ix>> {
        let id = node.id();
        if self.working.nodes().contains_key(&id) {
            return Err(TxError::DuplicateNodeId(id));
        }
        crate::validation::check_fresh_payload(id, &node).map_err(TxError::InvalidNode)?;
        self.working.add_node(node);
        Ok(self)
    }

    /// Crate-private infallible add for internal migrations (`meld`,
    /// `duplicate_subtree`) where id uniqueness is guaranteed by
    /// construction. Public callers should use [`GraphTransaction::add_node`].
    pub(crate) fn add_node_raw(&mut self, node: N) {
        self.working.add_node(node);
    }

    /// Create a link on the working copy, with the usual validation.
    ///
    /// # Errors
    /// Same as [`Graph::link`].
    pub fn link(&mut self, origin: Ix, dest: Ix) -> Result<&mut Self, LinkError<Ix>>
    where
        E: Default,
    {
        self.working.link(origin, dest)?;
        Ok(self)
    }

    /// Create a weighted link on the working copy, with the usual validation.
    ///
    /// # Errors
    /// Same as [`Graph::link_weighted`].
    pub fn link_weighted(
        &mut self,
        origin: Ix,
        dest: Ix,
        weight: E,
    ) -> Result<&mut Self, LinkError<Ix>> {
        self.working.link_weighted(origin, dest, weight)?;
        Ok(self)
    }

    /// Remove a link from the working copy.
    ///
    /// # Errors
    /// Same as [`Graph::unlink`].
    pub fn unlink(&mut self, origin: Ix, dest: Ix) -> Result<&mut Self, LinkError<Ix>> {
        self.working.unlink(origin, dest)?;
        Ok(self)
    }

    /// Remove a node (and its incident links) from the working copy. The
    /// returned payload is a clone: on rollback the original keeps its node.
    ///
    /// # Errors
    /// Same as [`Graph::remove_node`].
    pub fn remove_node(&mut self, id: Ix) -> Result<N, LinkError<Ix>> {
        self.working.remove_node(id)
    }

    /// Commit: assign the working copy back to the original graph. All
    /// operations have already been validated on the working copy, so commit
    /// itself is infallible. The closure state of the working copy (dormant
    /// or fresh) is carried over, exactly like the equivalent direct
    /// sequence of operations.
    pub fn commit(self) {
        *self.original = self.working;
    }

    /// Commit only if `validator` accepts the working copy (e.g.
    /// [`Graph::validate_global`] for a whole-graph guarantee on top of the
    /// per-operation checks). **Fail-closed**: on rejection the original is
    /// left strictly unchanged.
    ///
    /// # Errors
    /// [`TxError::CommitRejected`] with the validator's [`ValidationError`].
    pub fn commit_with<F>(self, validator: F) -> Result<(), TxError<Ix>>
    where
        F: FnOnce(&Graph<C, N, E, Ix>) -> Result<(), ValidationError<Ix>>,
    {
        validator(&self.working).map_err(TxError::CommitRejected)?;
        *self.original = self.working;
        Ok(())
    }

    /// Roll back: drop the working copy; the original graph is strictly
    /// unchanged (nodes, weights, adjacency and incremental closure).
    pub fn rollback(self) {}
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    //! Atomicity tests, including the closure state (via the pub(crate)
    //! `state_eq` helper: nodes, weights, adjacency, `desc`, `anc` and
    //! `closure_valid` compared strictly).
    use super::*;
    use crate::constraints::Dag;

    fn chain(n: i64) -> Graph<Dag> {
        let mut g: Graph<Dag> = Graph::new();
        for id in 1..=n {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        for id in 1..n {
            g.link(id, id + 1).unwrap();
        }
        g
    }

    #[test]
    fn commit_matches_the_equivalent_direct_sequence() {
        let direct = {
            let mut g = chain(3);
            g.link(1, 3).unwrap();
            g.unlink(2, 3).unwrap();
            g.add_node(Node::new(4, "n4"));
            g.link(3, 4).unwrap();
            g
        };
        let mut g = chain(3);
        {
            let mut tx = g.transaction();
            tx.link(1, 3).unwrap();
            tx.unlink(2, 3).unwrap();
            tx.add_node(Node::new(4, "n4")).unwrap();
            tx.link(3, 4).unwrap();
            tx.commit();
        }
        assert!(g.state_eq(&direct), "commit must equal the direct sequence");
    }

    #[test]
    fn error_at_any_operation_leaves_the_original_strictly_unchanged() {
        // Fresh closure on the original: the hardest case for atomicity.
        // Failures use unknown endpoints / duplicate links: sanity checks
        // that hold under every feature configuration (cycle detection is
        // skipped under `unchecked`).
        let mut g = chain(3);
        g.try_rebuild_closure().unwrap();
        let before = g.clone();

        // Failure on the FIRST operation.
        {
            let mut tx = g.transaction();
            assert!(tx.link(1, 99).is_err()); // unknown endpoint
            tx.rollback();
        }
        assert!(g.state_eq(&before), "original changed after op-1 failure");

        // Failure on a LATER operation, after successful writes.
        {
            let mut tx = g.transaction();
            tx.link(1, 3).unwrap(); // ok on the working copy
            tx.add_node(Node::new(4, "n4")).unwrap(); // ok
            assert!(tx.link(1, 3).is_err()); // duplicate link
            tx.rollback();
        }
        assert!(g.state_eq(&before), "original changed after mid-tx failure");

        // Dropping the transaction without commit also leaves it unchanged.
        {
            let mut tx = g.transaction();
            tx.link(1, 3).unwrap();
            // dropped here
        }
        assert!(g.state_eq(&before), "original changed after drop");
    }

    #[test]
    fn duplicate_node_id_is_refused() {
        let mut g = chain(2);
        let mut tx = g.transaction();
        let err = tx.add_node(Node::new(1, "dup")).unwrap_err();
        assert_eq!(err, TxError::DuplicateNodeId(1));
        tx.rollback();
        assert!(g.state_eq(&chain(2)));
    }

    #[test]
    fn commit_with_validator_fail_closed() {
        let mut g = chain(3);

        // Accepting validator: commit happens.
        {
            let mut tx = g.transaction();
            tx.link(1, 3).unwrap();
            tx.commit_with(|graph| graph.validate_global()).unwrap();
        }
        assert!(g.has_child(1, 3));

        // Rejecting validator: original strictly unchanged.
        let before = g.clone();
        {
            let mut tx = g.transaction();
            tx.unlink(1, 2).unwrap();
            let err = tx
                .commit_with(|_| {
                    Err(ValidationError::DomainRule {
                        rule: "test rule",
                        node: 1,
                    })
                })
                .unwrap_err();
            assert!(matches!(err, TxError::CommitRejected(_)));
        }
        assert!(
            g.state_eq(&before),
            "original changed after rejected commit"
        );
    }

    #[test]
    fn commit_with_rejects_a_globally_invalid_working_copy() {
        // Per-operation checks pass on the working copy (diamonds are allowed
        // under Dag), but the custom whole-graph validator rejects it:
        // fail-closed, the original keeps its empty adjacency.
        let mut h: Graph<Dag> = Graph::new();
        for id in 1..=4 {
            h.add_node(Node::new(id, format!("n{id}")));
        }
        let before = h.clone();
        {
            let mut tx = h.transaction();
            tx.link(1, 2).unwrap();
            tx.link(1, 3).unwrap();
            tx.link(2, 4).unwrap();
            tx.link(3, 4).unwrap(); // diamond 1->2->4 / 1->3->4 on the copy
            let err = tx
                .commit_with(|graph| {
                    if graph.has_diamond() {
                        Err(ValidationError::Diamond { from: 1, to: 4 })
                    } else {
                        Ok(())
                    }
                })
                .unwrap_err();
            assert!(matches!(err, TxError::CommitRejected(_)));
        }
        assert!(
            h.state_eq(&before),
            "original changed after rejected commit"
        );
        assert!(!h.has_child(1, 2));
    }

    #[test]
    fn remove_node_returns_payload_and_rolls_back_cleanly() {
        let mut g = chain(3);
        let before = g.clone();
        {
            let mut tx = g.transaction();
            let removed = tx.remove_node(2).unwrap();
            assert_eq!(removed.id, 2);
            tx.rollback();
        }
        assert!(
            g.state_eq(&before),
            "original changed after remove+rollback"
        );
        assert!(g.get(2).is_some());
    }
}
