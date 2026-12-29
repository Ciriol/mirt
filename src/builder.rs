//! Declarative graph builder with deferred, whole-graph validation
//! (phase 2 of the builder / global-validation plan).
//!
//! [`GraphBuilder`] accumulates typed operations ([`BuildOp`]) in a journal
//! and materializes the graph only at [`GraphBuilder::build`], through
//! crate-private raw primitives — no per-link incremental validation during
//! accumulation — then guarantees validity with
//! [`Graph::validate_global`](crate::model::Graph::validate_global) before
//! returning anything (**fail-closed**: an invalid graph is never exposed,
//! the partially built graph is dropped on error).
//!
//! References before declaration are allowed: nodes are applied first, then
//! links, both in journal order (deterministic). The closure policy follows
//! the phase-0 decision: [`GraphBuilder::build`] leaves the incremental
//! closure **dormant** (exactly like link-by-link construction from
//! `Graph::new()`); [`GraphBuilder::build_with_closure`] rebuilds it
//! explicitly (opt-in, O(V·(V+E)) — see `docs/benchmarks.md`).
//!
//! The journal stays available via [`GraphBuilder::ops`] and will serve as
//! the replay basis for the atomic transactions (phase 3).

use std::collections::HashSet;
use std::marker::PhantomData;

use crate::constraints::{Constraints, GlobalConstraints, Multitree};
use crate::index::IndexType;
use crate::model::{Graph, Node, NodeData};
use crate::validation::ValidationError;

/// A typed builder operation, accumulated in the builder's journal.
/// Also the unit of [`GraphBuilder::extend`] for batch imports, and the
/// future replay basis of the atomic transactions (phase 3).
///
/// `#[non_exhaustive]`: new variants may be added in minor releases
/// (P1 API contract, plan note 111).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum BuildOp<N, E, Ix: IndexType = i64> {
    /// Declare a node (its id is read from the payload via [`NodeData::id`]).
    AddNode(N),
    /// Declare a link `origin -> dest` carrying `weight`.
    Link {
        /// Link origin.
        origin: Ix,
        /// Link destination.
        dest: Ix,
        /// Edge weight (`E::default()` for unweighted links).
        weight: E,
    },
}

/// Error returned by [`GraphBuilder`]: the offending operation index when it
/// can be attributed, and the associated [`ValidationError`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum BuildError<Ix: IndexType = i64> {
    /// A node id was declared twice; `index` is the journal position of the
    /// offending declaration.
    #[error("duplicate node id {id} at operation {index}")]
    DuplicateNodeId {
        /// Journal position of the offending operation.
        index: usize,
        /// The duplicated node id.
        id: Ix,
    },
    /// The accumulated operations do not form a valid graph. `index` is the
    /// journal position of the offending operation when the violation can be
    /// attributed to one (unknown endpoint, self-loop, duplicate link during
    /// application), `None` when it is global (cycle, diamond, domain rule).
    #[error("invalid graph: {source}")]
    Validation {
        /// Journal position of the offending operation, when attributable.
        index: Option<usize>,
        /// The structured validation error.
        #[source]
        source: ValidationError<Ix>,
    },
}

/// Declarative builder for [`Graph`]: accumulate operations, get a validated
/// graph. See the module documentation for the guarantees.
#[derive(Debug)]
pub struct GraphBuilder<C: Constraints = Multitree, N = Node, E = (), Ix: IndexType = i64> {
    ops: Vec<BuildOp<N, E, Ix>>,
    seen_ids: HashSet<Ix>,
    _constraints: PhantomData<fn() -> C>,
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Default for GraphBuilder<C, N, E, Ix> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> GraphBuilder<C, N, E, Ix> {
    /// Create an empty builder.
    pub fn new() -> Self {
        GraphBuilder {
            ops: Vec::new(),
            seen_ids: HashSet::new(),
            _constraints: PhantomData,
        }
    }

    /// Declare a node. Duplicate ids are refused **immediately** (fail-fast);
    /// every other check is deferred to [`GraphBuilder::build`].
    ///
    /// The payload must satisfy the insertion contract
    /// (`validate::check_fresh_payload`): it reports its own id and carries
    /// **no** pre-filled adjacency — adjacency is declared through
    /// [`GraphBuilder::link`] / [`GraphBuilder::link_weighted`] only, so a
    /// payload cannot smuggle unvalidated links into the graph.
    ///
    /// # Errors
    /// [`BuildError::DuplicateNodeId`] if the id was already declared, or
    /// [`BuildError::Validation`] with the operation index if the payload
    /// carries pre-filled adjacency. Rejection is **atomic**: on error the
    /// builder is left unchanged — nothing is journaled and the id is not
    /// marked as seen, so it can be declared again afterwards.
    pub fn add_node(&mut self, node: N) -> Result<&mut Self, BuildError<Ix>> {
        let id = node.id();
        // Validate the payload before touching `seen_ids`, so that a rejected
        // declaration does not consume the id (the invariant « `seen_ids`
        // mirrors the journaled `AddNode` ops » stays exact on error paths).
        crate::validation::check_fresh_payload(id, &node).map_err(|source| {
            BuildError::Validation {
                index: Some(self.ops.len()),
                source,
            }
        })?;
        if !self.seen_ids.insert(id) {
            return Err(BuildError::DuplicateNodeId {
                index: self.ops.len(),
                id,
            });
        }
        self.ops.push(BuildOp::AddNode(node));
        Ok(self)
    }

    /// Declare an unweighted link (`E::default()` weight). Endpoints may be
    /// declared later; everything is checked at [`GraphBuilder::build`].
    pub fn link(&mut self, origin: Ix, dest: Ix) -> &mut Self
    where
        E: Default,
    {
        self.ops.push(BuildOp::Link {
            origin,
            dest,
            weight: E::default(),
        });
        self
    }

    /// Declare a weighted link. Endpoints may be declared later; everything
    /// is checked at [`GraphBuilder::build`].
    pub fn link_weighted(&mut self, origin: Ix, dest: Ix, weight: E) -> &mut Self {
        self.ops.push(BuildOp::Link {
            origin,
            dest,
            weight,
        });
        self
    }

    /// Inject a batch of operations (e.g. from an import). Applies the same
    /// per-operation checks as [`GraphBuilder::add_node`] and
    /// [`GraphBuilder::link_weighted`].
    ///
    /// # Errors
    /// The first [`BuildError`] encountered, with its journal index.
    pub fn extend(
        &mut self,
        ops: impl IntoIterator<Item = BuildOp<N, E, Ix>>,
    ) -> Result<&mut Self, BuildError<Ix>> {
        for op in ops {
            match op {
                BuildOp::AddNode(node) => {
                    self.add_node(node)?;
                }
                BuildOp::Link {
                    origin,
                    dest,
                    weight,
                } => {
                    self.link_weighted(origin, dest, weight);
                }
            }
        }
        Ok(self)
    }

    /// The accumulated journal (also the future replay basis of the atomic
    /// transactions, phase 3).
    pub fn ops(&self) -> &[BuildOp<N, E, Ix>] {
        &self.ops
    }

    /// Number of accumulated operations.
    pub fn len(&self) -> usize {
        self.ops.len()
    }

    /// Whether no operation was accumulated yet.
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// Materialize the graph: apply nodes then links in journal order through
    /// crate-private raw primitives, then run
    /// [`Graph::validate_global`](crate::model::Graph::validate_global).
    /// **Fail-closed**: the graph is returned only if valid. The incremental
    /// closure stays **dormant** (phase-0 decision), exactly like link-by-link
    /// construction from `Graph::new()`.
    ///
    /// # Errors
    /// [`BuildError`] with the offending operation index when attributable,
    /// and the associated [`ValidationError`].
    pub fn build(self) -> Result<Graph<C, N, E, Ix>, BuildError<Ix>>
    where
        C: GlobalConstraints,
    {
        self.build_internal(false)
    }

    /// Same as [`GraphBuilder::build`], but rebuilds the transitive closure
    /// before returning: the O(1) link checks (`reaches`) are then active.
    /// Opt-in cost: one fail-closed [`Graph::try_rebuild_closure`]
    /// (validation + O(V·(V+E)) rebuild — ~176 ms on a dense n=1000 DAG,
    /// phase-0 baseline, `docs/benchmarks.md`); the whole-graph validation is
    /// performed by the rebuild itself, so nothing is validated twice.
    ///
    /// # Errors
    /// Same as [`GraphBuilder::build`].
    pub fn build_with_closure(self) -> Result<Graph<C, N, E, Ix>, BuildError<Ix>>
    where
        C: GlobalConstraints,
    {
        self.build_internal(true)
    }

    fn build_internal(self, fresh_closure: bool) -> Result<Graph<C, N, E, Ix>, BuildError<Ix>>
    where
        C: GlobalConstraints,
    {
        // Split the journal: nodes first, then links, both in journal order
        // (deterministic; references before declaration are allowed).
        let mut nodes: Vec<N> = Vec::new();
        let mut links: Vec<(usize, Ix, Ix, E)> = Vec::new();
        for (index, op) in self.ops.into_iter().enumerate() {
            match op {
                BuildOp::AddNode(node) => nodes.push(node),
                BuildOp::Link {
                    origin,
                    dest,
                    weight,
                } => links.push((index, origin, dest, weight)),
            }
        }

        let mut g: Graph<C, N, E, Ix> = Graph::default();
        for node in nodes {
            // Ids are unique (checked at declaration time).
            g.add_node(node);
        }

        let mut applied: HashSet<(Ix, Ix)> = HashSet::new();
        for (index, origin, dest, weight) in links {
            if origin == dest {
                return Err(BuildError::Validation {
                    index: Some(index),
                    source: ValidationError::SelfLoop(origin),
                });
            }
            if !g.nodes().contains_key(&origin) || !g.nodes().contains_key(&dest) {
                return Err(BuildError::Validation {
                    index: Some(index),
                    source: ValidationError::DanglingLink {
                        from: origin,
                        to: dest,
                    },
                });
            }
            if !applied.insert((origin, dest)) {
                return Err(BuildError::Validation {
                    index: Some(index),
                    source: ValidationError::DuplicateLink {
                        from: origin,
                        to: dest,
                    },
                });
            }
            g.apply_link_raw(origin, dest, weight);
        }

        if fresh_closure {
            // Fail-closed rebuild: try_rebuild_closure runs the whole-graph
            // validation itself before marking the closure fresh — the same
            // check as the dormant path below, so nothing is validated twice.
            g.try_rebuild_closure()
                .map_err(|source| BuildError::Validation {
                    index: None,
                    source,
                })?;
        } else {
            // Fail-closed: nothing is returned until the whole graph validates.
            g.validate_global()
                .map_err(|source| BuildError::Validation {
                    index: None,
                    source,
                })?;
        }
        Ok(g)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    //! Unit tests: fail-closed behavior, error attribution, closure policy.
    //! `closure_fresh` is pub(crate), which makes the closure policy
    //! observable here.
    use super::*;
    use crate::constraints::Dag;

    fn dag_builder(ids: &[i64]) -> GraphBuilder<Dag> {
        let mut b: GraphBuilder<Dag> = GraphBuilder::new();
        for &id in ids {
            b.add_node(Node::new(id, format!("n{id}"))).unwrap();
        }
        b
    }

    #[test]
    fn empty_build_yields_empty_graph() {
        let b: GraphBuilder<Dag> = GraphBuilder::new();
        assert!(b.is_empty());
        let g = b.build().unwrap();
        assert!(g.all_ids().is_empty());
        assert_eq!(g.validate_global(), Ok(()));
    }

    #[test]
    fn references_before_declaration_are_allowed() {
        let mut b: GraphBuilder<Dag> = GraphBuilder::new();
        b.link(1, 2); // declared before the nodes
        b.add_node(Node::new(1, "n1")).unwrap();
        b.add_node(Node::new(2, "n2")).unwrap();
        let g = b.build().unwrap();
        assert!(g.has_child(1, 2));
        assert_eq!(g.validate_global(), Ok(()));
    }

    #[test]
    fn duplicate_node_id_is_refused_immediately_with_index() {
        let mut b = dag_builder(&[1]);
        let err = b.add_node(Node::new(1, "again")).unwrap_err();
        assert_eq!(err, BuildError::DuplicateNodeId { index: 1, id: 1 });
    }

    #[test]
    fn unknown_endpoint_is_attributed_to_its_operation() {
        let mut b = dag_builder(&[1]);
        b.link(1, 99); // journal index 1
        let err = b.build().unwrap_err();
        assert_eq!(
            err,
            BuildError::Validation {
                index: Some(1),
                source: ValidationError::DanglingLink { from: 1, to: 99 },
            }
        );
    }

    #[test]
    fn self_loop_is_attributed_to_its_operation() {
        let mut b = dag_builder(&[1]);
        b.link(1, 1);
        let err = b.build().unwrap_err();
        assert_eq!(
            err,
            BuildError::Validation {
                index: Some(1),
                source: ValidationError::SelfLoop(1),
            }
        );
    }

    #[test]
    fn duplicate_link_is_attributed_to_its_operation() {
        let mut b = dag_builder(&[1, 2]);
        b.link(1, 2);
        b.link(1, 2); // journal index 3
        let err = b.build().unwrap_err();
        assert_eq!(
            err,
            BuildError::Validation {
                index: Some(3),
                source: ValidationError::DuplicateLink { from: 1, to: 2 },
            }
        );
    }

    #[test]
    fn cycle_is_rejected_fail_closed_without_index() {
        let mut b = dag_builder(&[1, 2]);
        b.link(1, 2);
        b.link(2, 1);
        let err = b.build().unwrap_err();
        assert!(matches!(
            err,
            BuildError::Validation {
                index: None,
                source: ValidationError::Cycle { .. },
            }
        ));
    }

    #[test]
    fn diamond_is_rejected_under_multitree_but_allowed_under_dag() {
        let mut b: GraphBuilder<Multitree> = GraphBuilder::new();
        for id in 1..=4 {
            b.add_node(Node::new(id, format!("n{id}"))).unwrap();
        }
        b.link(1, 2);
        b.link(1, 3);
        b.link(2, 4);
        b.link(3, 4);
        assert!(matches!(
            b.build().unwrap_err(),
            BuildError::Validation {
                index: None,
                source: ValidationError::Diamond { .. },
            }
        ));

        let mut d = dag_builder(&[1, 2, 3, 4]);
        d.link(1, 2);
        d.link(1, 3);
        d.link(2, 4);
        d.link(3, 4);
        assert_eq!(d.build().unwrap().validate_global(), Ok(()));
    }

    #[test]
    fn build_leaves_closure_dormant_and_build_with_closure_rebuilds_it() {
        let mut b = dag_builder(&[1, 2, 3]);
        b.link(1, 2);
        b.link(2, 3);
        let g = b.build().unwrap();
        assert!(!g.closure_fresh(), "build() keeps the closure dormant");

        let mut b = dag_builder(&[1, 2, 3]);
        b.link(1, 2);
        b.link(2, 3);
        let g = b.build_with_closure().unwrap();
        assert!(g.closure_fresh(), "build_with_closure() rebuilds it");
        assert!(g.is_ancestor(1, 3));
    }

    #[test]
    fn weighted_links_keep_their_weights() {
        let mut b: GraphBuilder<Dag, Node, f64> = GraphBuilder::new();
        b.add_node(Node::new(1, "n1")).unwrap();
        b.add_node(Node::new(2, "n2")).unwrap();
        b.link_weighted(1, 2, 2.5);
        let g = b.build().unwrap();
        assert_eq!(g.edge_weight(1, 2), Some(&2.5));
    }

    #[test]
    fn extend_applies_the_same_checks_with_indices() {
        let mut b: GraphBuilder<Dag> = GraphBuilder::new();
        b.extend([
            BuildOp::AddNode(Node::new(1, "n1")),
            BuildOp::AddNode(Node::new(2, "n2")),
            BuildOp::Link {
                origin: 1,
                dest: 2,
                weight: (),
            },
        ])
        .unwrap();
        assert_eq!(b.len(), 3);
        assert_eq!(b.build().unwrap().validate_global(), Ok(()));

        let mut b: GraphBuilder<Dag> = GraphBuilder::new();
        let err = b
            .extend([
                BuildOp::AddNode(Node::new(1, "n1")),
                BuildOp::AddNode(Node::new(1, "dup")),
            ])
            .unwrap_err();
        assert_eq!(err, BuildError::DuplicateNodeId { index: 1, id: 1 });
    }

    #[test]
    fn errors_are_deterministic() {
        fn failing() -> BuildError<i64> {
            let mut b = dag_builder(&[1, 2]);
            b.link(1, 2);
            b.link(2, 1);
            b.link(1, 99);
            b.build().unwrap_err()
        }
        assert_eq!(failing(), failing());
    }
}
