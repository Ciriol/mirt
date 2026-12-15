//! Link constraints for [`crate::model::Graph`].
//!
//! A graph is parameterized by a constraint set `C: Constraints`. The
//! default, [`Multitree`], keeps the strict behaviour: no cycles and no
//! diamonds (a unique directed path between any two comparable nodes —
//! Furnas & Zacks, CHI'94; Kirsh, CHI'94). [`Dag`] relaxes the diamond rule and
//! accepts any acyclic graph, like a general version-control history
//! (criss-cross merges allowed, cf. the merge literature; the strict/general
//! dichotomy for LCA constraints is formalized in arXiv:2511.07965).
//!
//! The crate is general-purpose: none of the constraint sets below knows about
//! dates. Domain rules such as "date nodes stay rooted" (inherited from the
//! grit-rs task manager) are opt-in via the [`DateRooted`] combinator, which
//! wraps any constraint set.
//!
//! Algorithms that need the unique-path property (singular
//! `lowest_common_ancestor`, `meld`, `check_invariants`) are bounded by
//! [`UniquePath`], which only [`Multitree`] (and wrappers around it) implement.

use std::fmt;
use std::marker::PhantomData;

use crate::index::IndexType;
use crate::model::{Graph, LinkError, NodeData};

/// A set of constraints checked when a link is added.
///
/// `check_link` receives the graph **already containing the tentative
/// `origin -> dest` edge**, plus the endpoints, and returns the first
/// violated constraint, if any. It is generic over the graph's constraint set
/// `G` (so combinators like [`DateRooted`] can delegate to the wrapped set on
/// the *wrapper's* graph), the node payload `N` and the edge weight `E`.
pub trait Constraints: Sized + 'static {
    /// Validate the tentative graph state (edge `origin -> dest` already added).
    fn check_link<G: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
        g: &Graph<G, N, E, Ix>,
        origin: Ix,
        dest: Ix,
    ) -> Result<(), LinkError<Ix>>;
}

/// Marker trait for constraint sets that guarantee a **unique directed path**
/// between any two comparable nodes (equivalently: no diamonds, Kirsh CHI'94).
/// Implemented by [`Multitree`] and by [`DateRooted<Multitree>`]; algorithms
/// whose correctness relies on path uniqueness take a `where C: UniquePath`
/// bound.
pub trait UniquePath: Constraints {}

/// Strict multitree constraints (default): no self-loops, no cycles, no
/// diamonds. Purely structural — date nodes are *not* special here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Multitree;

impl Constraints for Multitree {
    fn check_link<G: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
        g: &Graph<G, N, E, Ix>,
        _origin: Ix,
        _dest: Ix,
    ) -> Result<(), LinkError<Ix>> {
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
    fn check_link<G: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
        g: &Graph<G, N, E, Ix>,
        _origin: Ix,
        _dest: Ix,
    ) -> Result<(), LinkError<Ix>> {
        if g.has_back_edge() {
            return Err(LinkError::Cycle);
        }
        Ok(())
    }
}

/// Constraint combinator: **date nodes stay rooted** (opt-in).
///
/// Wraps any constraint set `C` and additionally rejects any link whose
/// destination is a date node (a node for which
/// [`NodeData::is_date_node`] returns `true` — for the default [`crate::model::Node`]
/// payload, a node named with a strict `YYYY-MM-DD` date). This is the
/// grit-rs task-manager rule, kept out of the default constraints so the
/// crate stays general-purpose; use `Graph<DateRooted<Multitree>>` (or
/// `DateRooted<Dag>`) to get it back.
///
/// `DateRooted<C>` preserves [`UniquePath`] when `C` has it.
pub struct DateRooted<C>(PhantomData<fn() -> C>);

impl<C> DateRooted<C> {
    /// Wrap the constraint set `C`.
    pub const fn new() -> Self {
        DateRooted(PhantomData)
    }
}

impl<C> Default for DateRooted<C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C> Clone for DateRooted<C> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<C> Copy for DateRooted<C> {}

impl<C> fmt::Debug for DateRooted<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DateRooted")
    }
}

impl<C> PartialEq for DateRooted<C> {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl<C> Eq for DateRooted<C> {}

impl<C: Constraints> Constraints for DateRooted<C> {
    fn check_link<G: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
        g: &Graph<G, N, E, Ix>,
        origin: Ix,
        dest: Ix,
    ) -> Result<(), LinkError<Ix>> {
        if g.get(dest).is_some_and(|n| n.is_date_node()) {
            return Err(LinkError::CannotUnrootDateNode);
        }
        C::check_link(g, origin, dest)
    }
}

impl<C: UniquePath> UniquePath for DateRooted<C> {}
