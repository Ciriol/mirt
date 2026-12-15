//! Link constraints for [`crate::model::Graph`].
//!
//! A graph is parameterized by a constraint set `C: Constraints`. The
//! default, [`Multitree`], keeps the strict 0.1.0 behaviour: no cycles and no
//! diamonds (a unique directed path between any two comparable nodes —
//! Furnas & Zacks, CHI'94; Kirsh, CHI'94). [`Dag`] relaxes the diamond rule and
//! accepts any acyclic graph, like a general version-control history
//! (criss-cross merges allowed, cf. the merge literature; the strict/general
//! dichotomy for LCA constraints is formalized in arXiv:2511.07965).
//!
//! Algorithms that need the unique-path property (singular
//! `lowest_common_ancestor`, `meld`, `check_invariants`) are bounded by
//! [`UniquePath`], which only [`Multitree`] implements.

use crate::model::{Graph, LinkError, NodeData};

/// A set of constraints checked when a link is added.
///
/// `check_link` receives the graph **already containing the tentative
/// `origin -> dest` edge** and returns the first violated constraint, if any.
/// It is generic over the node payload `N` and edge weight `E` so that any
/// `Graph<C, N, E>` can be validated.
pub trait Constraints: Sized + 'static {
    /// Validate the tentative graph state.
    fn check_link<N: NodeData, E>(g: &Graph<Self, N, E>) -> Result<(), LinkError>;
}

/// Marker trait for constraint sets that guarantee a **unique directed path**
/// between any two comparable nodes (equivalently: no diamonds, Kirsh CHI'94).
/// Only implemented by [`Multitree`]; algorithms whose correctness relies on
/// path uniqueness take a `where C: UniquePath` bound.
pub trait UniquePath: Constraints {}

/// Strict multitree constraints (default): no self-loops, no cycles, no
/// diamonds, date nodes stay rooted — the exact 0.1.0 invariant set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Multitree;

impl Constraints for Multitree {
    fn check_link<N: NodeData, E>(g: &Graph<Self, N, E>) -> Result<(), LinkError> {
        if g.has_back_edge() {
            return Err(LinkError::Cycle);
        }
        if g.has_diamond() {
            return Err(LinkError::Diamond);
        }
        Ok(())
    }
}

impl UniquePath for Multitree {}

/// Relaxed DAG constraints: acyclicity only, diamonds are allowed. Suitable
/// for general DAG histories (e.g. merge commits with multiple merge bases);
/// path uniqueness and the singular LCA are not guaranteed under this set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Dag;

impl Constraints for Dag {
    fn check_link<N: NodeData, E>(g: &Graph<Self, N, E>) -> Result<(), LinkError> {
        if g.has_back_edge() {
            return Err(LinkError::Cycle);
        }
        Ok(())
    }
}
