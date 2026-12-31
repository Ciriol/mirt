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
use crate::validation::ValidationError;

/// A set of constraints checked when a link is about to be added.
///
/// `check_link` receives the graph **without** the tentative `origin -> dest`
/// edge and must answer: *would adding that edge violate the constraint?*
/// Local reachability checks (e.g. `g.is_ancestor(dest, origin)` detects a
/// cycle) answer that without cloning the graph per link. It is generic over
/// the graph's constraint set `G` (so combinators like [`DateRooted`] can
/// delegate to the wrapped set on the *wrapper's* graph), the node payload
/// `N` and the edge weight `E`.
pub trait Constraints: Sized + 'static {
    /// Validate a tentative link `origin -> dest` (edge not yet added).
    ///
    /// # Complexity
    ///
    /// Depends on the constraint set: each built-in implementation documents
    /// its own cost in its `# Complexity` section ([`Multitree`], [`Dag`],
    /// [`DateRooted`]). Built-in checks perform only local reachability
    /// queries on the graph — no per-link clone.
    ///
    /// # Errors
    ///
    /// The first violated constraint as a [`LinkError`] (`SelfLoop`, `Cycle`,
    /// `Diamond`, `CannotUnrootDateNode`, …, depending on the set).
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

/// Whole-graph constraints, checked by [`Graph::validate_global`] after the
/// structural checks ([`crate::validation`]: node storage, adjacency,
/// weights, acyclicity) have passed.
///
/// Separate from [`Constraints`] on purpose: existing external implementors
/// of [`Constraints`] keep compiling unchanged — a constraint set opts in to
/// global validation by implementing this trait. Initial implementations:
/// [`Multitree`] (rejects diamonds, with witness), [`Dag`] (adds nothing)
/// and [`DateRooted<C>`] (delegates to `C`, then checks its domain rule).
pub trait GlobalConstraints: Constraints {
    /// Validate the whole graph against this constraint set. Called only
    /// after the structural checks passed (no dangling id, no asymmetric
    /// link, acyclic graph). Generic over the graph's constraint parameter
    /// `G` (like [`Constraints::check_link`]) so combinators like
    /// [`DateRooted`] can delegate to the wrapped set on the *wrapper's*
    /// graph.
    fn check_global<G: GlobalConstraints, N: NodeData<Ix>, E, Ix: IndexType>(
        g: &Graph<G, N, E, Ix>,
    ) -> Result<(), ValidationError<Ix>>;

    /// Validate a graph after [`Graph::update_payload`] installed a candidate
    /// at `id`. The candidate identity has already been checked and adjacency
    /// and weights are unchanged.
    ///
    /// The default runs [`Graph::validate_global`], so external constraint
    /// sets remain fail-closed even when the incremental closure is fresh.
    /// An implementation may override this only when its cheaper check is
    /// equivalent for every graph state accepted by its public mutators.
    /// Freshness alone is not a certificate for arbitrary external rules:
    /// [`Graph::backprop`] and [`Graph::edge_weight_mut`] can change payload
    /// or weight values while preserving it.
    fn check_payload_update<G: GlobalConstraints, N: NodeData<Ix>, E, Ix: IndexType>(
        g: &Graph<G, N, E, Ix>,
        id: Ix,
    ) -> Result<(), ValidationError<Ix>> {
        let _ = id;
        g.validate_global()
    }
}

/// Strict multitree constraints (default): no self-loops, no cycles, no
/// diamonds. Purely structural — date nodes are *not* special here.
///
/// The self-loop rule is enforced by the API guards
/// ([`Graph::validate_new_link`], [`Graph::link_weighted`]) *and*, as
/// defense-in-depth, by [`Constraints::check_link`] itself, so a direct
/// call to the trait on `origin == dest` is rejected too.
///
/// Trees and forests are special cases: a **tree** is a connected
/// `Multitree` with a single root and at most one parent per node; a
/// **forest** is a `Multitree` whose connected components are trees.
/// Several roots are allowed — connectivity is *not* required; the
/// invariants above are checked per component. Note: with several roots,
/// two nodes may have several *incomparable* lowest common ancestors
/// (unique paths only hold between comparable nodes) — use
/// [`crate::model::Graph::lowest_common_ancestors`]; the singular
/// [`crate::model::Graph::lowest_common_ancestor`] returns the smallest-id
/// one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Multitree;

impl Constraints for Multitree {
    /// Validate a tentative link under the strict multitree constraints:
    /// rejects a self-loop (`origin == dest`, an O(1) check performed first),
    /// a cycle (`dest` already reaches `origin`) and a diamond (the
    /// new edge would close a second directed path between some pair).
    ///
    /// # Complexity
    ///
    /// The self-loop check is **O(1)** (a plain id comparison, no graph
    /// lookup). Then two reachability queries on the graph *without* the
    /// tentative edge, on a graph with `V` nodes and `E` links:
    ///
    /// - **Fresh incremental closure** ([`Graph::try_rebuild_closure`] called
    ///   after the last structural change): the cycle check is **O(1)** on
    ///   average (hash-set lookup); the diamond check clones the `desc`/`anc`
    ///   closure sets of `dest`/`origin` and scans ancestor × descendant
    ///   memberships — worst case **O(V²)**, typically near-linear on sparse
    ///   graphs.
    /// - **Dormant closure** (the default): on-the-fly BFS — **O(V+E)** for
    ///   the cycle check, up to **O(V·(V+E))** for the diamond check (one
    ///   O(V+E) traversal per ancestor of `origin`, plus output sorting).
    ///
    /// Measured: **~4.5 µs/link** for the full check on the n=600 multitree
    /// benchmark with a dormant closure (`cargo bench -- validate_new_link`,
    /// 2026-12-29); see `docs/benchmarks.md` for the closure-policy
    /// benchmarks.
    ///
    /// # Errors
    ///
    /// [`LinkError::SelfLoop`] (when `origin == dest`), [`LinkError::Cycle`]
    /// or [`LinkError::Diamond`].
    fn check_link<G: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
        g: &Graph<G, N, E, Ix>,
        origin: Ix,
        dest: Ix,
    ) -> Result<(), LinkError<Ix>> {
        // Defense-in-depth (C5, note vault 125, arbitrage mainteneur 2026-12-29) :
        // les gardes API (validate_new_link / link_weighted) rejettent déjà
        // origin == dest avec LinkError::SelfLoop avant d'appeler check_link ;
        // cette garde aligne le trait sur son contrat documenté (« no self-loops »)
        // pour tout appelant direct de check_link. Coût O(1).
        if origin == dest {
            return Err(LinkError::SelfLoop);
        }
        // Adding origin -> dest creates a cycle iff dest already reaches origin.
        if g.reaches(dest, origin) {
            return Err(LinkError::Cycle);
        }
        // ... and a diamond iff the new edge closes two distinct paths between
        // some pair (a, b) — see Graph::link_creates_diamond (caught by the
        // property test of random op sequences in tests/model.rs).
        if g.link_creates_diamond(origin, dest) {
            return Err(LinkError::Diamond);
        }
        Ok(())
    }
}

impl UniquePath for Multitree {}

impl GlobalConstraints for Multitree {
    fn check_global<G: GlobalConstraints, N: NodeData<Ix>, E, Ix: IndexType>(
        g: &Graph<G, N, E, Ix>,
    ) -> Result<(), ValidationError<Ix>> {
        // The graph is acyclic here (structural checks passed), so every
        // component has a root and the root-anchored DFS finds any diamond.
        if let Some((from, to)) = g.find_diamond() {
            return Err(ValidationError::Diamond { from, to });
        }
        Ok(())
    }

    fn check_payload_update<G: GlobalConstraints, N: NodeData<Ix>, E, Ix: IndexType>(
        g: &Graph<G, N, E, Ix>,
        _id: Ix,
    ) -> Result<(), ValidationError<Ix>> {
        // Rebuilding validates first and structural bypasses invalidate the
        // closure. backprop/sort_children/edge_weight_mut may preserve it,
        // but do not alter the state Multitree reads: key==id, adjacency
        // membership, weight keys, acyclicity and diamonds. NodeData's purity
        // contract keeps payload hooks from changing other nodes implicitly.
        if g.closure_fresh() {
            Ok(())
        } else {
            g.validate_global()
        }
    }
}

/// Relaxed DAG constraints: acyclicity only, diamonds are allowed. Suitable
/// for general DAG histories (e.g. merge commits with multiple merge bases);
/// path uniqueness and the singular LCA are not guaranteed under this set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Dag;

impl Constraints for Dag {
    /// Validate a tentative link under the relaxed DAG constraints: rejects
    /// a self-loop (`origin == dest`, an O(1) check performed first) and a
    /// cycle (`dest` already reaches `origin`); diamonds are allowed.
    ///
    /// # Complexity
    ///
    /// The self-loop check is **O(1)** (a plain id comparison, no graph
    /// lookup). Then one reachability query on a graph with `V` nodes and
    /// `E` links:
    /// **O(1)** on average with a fresh incremental closure
    /// ([`Graph::try_rebuild_closure`]), **O(V+E)** otherwise (on-the-fly
    /// BFS). Measured on a random n=1000 DAG (`docs/benchmarks.md`):
    /// ~119 ns with a fresh closure, ~22.8 µs with a dormant one.
    ///
    /// # Errors
    ///
    /// [`LinkError::SelfLoop`] (when `origin == dest`) or
    /// [`LinkError::Cycle`].
    fn check_link<G: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
        g: &Graph<G, N, E, Ix>,
        origin: Ix,
        dest: Ix,
    ) -> Result<(), LinkError<Ix>> {
        // Defense-in-depth (C5, note vault 125, arbitrage mainteneur 2026-12-29) :
        // les gardes API (validate_new_link / link_weighted) rejettent déjà
        // origin == dest avec LinkError::SelfLoop avant d'appeler check_link ;
        // cette garde aligne le trait sur son contrat documenté (« no self-loops »)
        // pour tout appelant direct de check_link. Coût O(1).
        if origin == dest {
            return Err(LinkError::SelfLoop);
        }
        // Adding origin -> dest creates a cycle iff dest already reaches origin.
        if g.reaches(dest, origin) {
            return Err(LinkError::Cycle);
        }
        Ok(())
    }
}

impl GlobalConstraints for Dag {
    fn check_global<G: GlobalConstraints, N: NodeData<Ix>, E, Ix: IndexType>(
        _g: &Graph<G, N, E, Ix>,
    ) -> Result<(), ValidationError<Ix>> {
        // Acyclicity is already guaranteed by the structural checks;
        // `Dag` allows diamonds, so there is nothing left to verify.
        Ok(())
    }

    fn check_payload_update<G: GlobalConstraints, N: NodeData<Ix>, E, Ix: IndexType>(
        g: &Graph<G, N, E, Ix>,
        _id: Ix,
    ) -> Result<(), ValidationError<Ix>> {
        // Same fresh-closure validity certificate as Multitree; Dag adds no
        // payload-sensitive rule and allows diamonds.
        if g.closure_fresh() {
            Ok(())
        } else {
            g.validate_global()
        }
    }
}

/// Constraint combinator: **date nodes stay rooted** (opt-in).
///
/// Wraps any constraint set `C` and additionally rejects any link whose
/// destination is a date node (a node for which
/// [`NodeData::is_date_node`] returns `true` — for the default [`crate::model::Node`]
/// payload, a node named with a date-scale name, see
/// [`crate::model::is_date_name`]: `YYYY-MM-DD`, `YYYY`, `YYYY-Www`,
/// instants, deep time). This is the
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
    /// Validate a tentative link: rejects links whose destination is a date
    /// node **first** (the opt-in domain rule — so `CannotUnrootDateNode`
    /// wins over any structural error, including a self-loop whose
    /// destination is a date node), then delegates to `C::check_link`
    /// (which itself rejects `origin == dest` with [`LinkError::SelfLoop`]).
    ///
    /// # Complexity
    ///
    /// The date-node check is **O(1)** in the graph size (one node lookup
    /// plus the payload's `is_date_node` — a fixed-size `YYYY-MM-DD` name
    /// check for the default [`crate::model::Node`] payload); the total cost
    /// is that of `C::check_link` plus a constant.
    ///
    /// # Errors
    ///
    /// [`LinkError::CannotUnrootDateNode`], or the error returned by
    /// `C::check_link`.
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

impl<C: GlobalConstraints> GlobalConstraints for DateRooted<C> {
    fn check_global<G: GlobalConstraints, N: NodeData<Ix>, E, Ix: IndexType>(
        g: &Graph<G, N, E, Ix>,
    ) -> Result<(), ValidationError<Ix>> {
        C::check_global(g)?;
        // Domain rule: a date node must stay a root (no parents) — the
        // global counterpart of the per-link `CannotUnrootDateNode` check.
        for &id in &g.all_ids() {
            if let Some(n) = g.get(id)
                && n.is_date_node()
                && !g.parents(id).is_empty()
            {
                return Err(ValidationError::DomainRule {
                    rule: "date node stays rooted (no parents)",
                    node: id,
                });
            }
        }
        Ok(())
    }

    fn check_payload_update<G: GlobalConstraints, N: NodeData<Ix>, E, Ix: IndexType>(
        g: &Graph<G, N, E, Ix>,
        id: Ix,
    ) -> Result<(), ValidationError<Ix>> {
        if !g.closure_fresh() {
            return g.validate_global();
        }

        // Preserve the wrapped constraints. Their default implementation
        // still performs full validation; built-ins use the fresh certificate.
        C::check_payload_update(g, id)?;
        // NodeData's purity contract confines hook changes to the edited payload.
        if g.get(id).is_some_and(|n| n.is_date_node()) && !g.parents(id).is_empty() {
            return Err(ValidationError::DomainRule {
                rule: "date node stays rooted (no parents)",
                node: id,
            });
        }
        Ok(())
    }
}
