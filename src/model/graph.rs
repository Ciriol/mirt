//! Structure `Graph` (stockage nodes/adj/weights + closure) et opérations de
//! construction/gestion (new, add_node, link, unlink, remove_node, compact_ids,
//! validate_new_link…). Déplacé depuis `model/mod.rs` — chantier A4 lot 2
//! (note vault 127, arbitrages actés 2026-12-31).
//! Les champs passent en `pub(super)` (arbitrage A4 #3) : visibles dans
//! `model` et ses sous-modules, jamais hors de `model/`.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::marker::PhantomData;

use super::{LinkError, Node, NodeData};
use crate::constraints::{Constraints, Multitree};
use crate::index::IndexType;
use crate::validation::ValidationError;

/// Adjacency lists of a single node, owned by [`Graph`] (field `adj`) since
/// chantier A2 (note 126): the node payload no longer carries `parents`/
/// `children`. Crate-visible so that unit tests of any `src/` module can
/// build incoherent fixtures through [`Graph::adj_mut_raw`] or direct field
/// access (same-module tests).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Adj<Ix: IndexType = i64> {
    /// Parent ids (incoming links).
    pub parents: Vec<Ix>,
    /// Child ids (outgoing links).
    pub children: Vec<Ix>,
}

/// A constrained DAG of nodes with directed parent -> child links.
///
/// The type parameter `C` selects the link constraints (see
/// [`crate::constraints`]): `Graph` alone means `Graph<Multitree>`, the strict
/// default where multiple parents are allowed (cross links) but cycles and
/// diamonds are not. Use `Graph<Dag>` for a general acyclic graph.
///
/// `N` is the node payload (see [`NodeData`]; default: the domain [`Node`]) and
/// `E` the edge weight type (default: `()`, i.e. unweighted). A general-purpose
/// use can plug its own payload and weights:
/// `Graph<Multitree, MyPayload, f64>`.
///
/// **Security note (deserialization)**: since chantier A2 (note 126) the
/// format is serde v2 (`nodes` + explicit `links`) and `Deserialize` is
/// **fail-closed for per-node and per-link reconstruction**: it rebuilds
/// through the validated paths (`try_add_node` + `link_weighted`), so any
/// incoherent input (duplicate id, link to an unknown id, cycle, diamond under
/// `Multitree`, missing weight) is refused with a structured error instead of
/// being accepted as-is. It deliberately keeps only the `C: Constraints` bound
/// and does not invoke arbitrary custom `GlobalConstraints::check_global`
/// rules; use [`Graph::deserialize_validated`] (when `C: GlobalConstraints`)
/// or call [`Graph::validate_global`] explicitly for whole-graph validation of
/// untrusted input. The incremental closure stays dormant after
/// deserialization — call [`Graph::try_rebuild_closure`] explicitly.
/// `Serialize` is fail-closed too: a link without a weight entry (incoherent
/// graph) fails the serialization instead of being silently dropped.
/// Algorithms remain hardened against incoherent graphs built through the
/// documented low-level bypasses (no panic on the audited paths; **not** a
/// blanket guarantee — the audit is path-by-path, and `get_mut` remains a
/// documented low-level bypass).
pub struct Graph<C: Constraints = Multitree, N = Node, E = (), Ix: IndexType = i64> {
    /// Node storage. Private on purpose: mutating it directly would bypass link
    /// validation and could break the constraint invariants. Use `nodes()` to
    /// read, and `link`/`unlink`/`add_node` to modify.
    pub(super) nodes: HashMap<Ix, N>,
    /// Adjacency lists, keyed by node id (chantier A2, note 126): the payload
    /// `N` no longer carries `parents`/`children`. Private; read through
    /// [`Graph::parents`] / [`Graph::children`], mutate through the validated
    /// link operations (`link_weighted`/`unlink`/`remove_node`/…) or, from
    /// unit tests only, [`Graph::adj_mut_raw`].
    ///
    /// **Dense invariant**: every id present in `nodes` has an entry here
    /// (possibly empty) — created by `add_node`/`try_add_node`, removed by
    /// `remove_node`, remapped by `compact_ids`. The `Vec` entries may still
    /// reference dangling ids on incoherent graphs built through the
    /// low-level bypasses: that is what [`crate::validation`] detects, not the
    /// type.
    pub(super) adj: HashMap<Ix, Adj<Ix>>,
    /// Edge weights, keyed by `(origin, dest)`. Private for the same reason as
    /// `nodes`; use `edge_weight`/`link_weighted`/`unlink`.
    pub(super) weights: HashMap<(Ix, Ix), E>,
    /// Incremental transitive closure, forward: `desc[x]` = nodes reachable
    /// from `x`. Updated incrementally by `link_weighted` **only while
    /// `closure_valid` is true**; `unlink`/`remove_node`/`compact_ids` mark the
    /// closure stale without rebuilding it. Skipped by serde — after
    /// deserializing, call [`Graph::try_rebuild_closure`] (until then, constraint
    /// checks fall back to on-the-fly reachability).
    pub(super) desc: HashMap<Ix, HashSet<Ix>>,
    /// Incremental transitive closure, backward: `anc[x]` = nodes that reach
    /// `x`. Same maintenance rules as `desc`.
    pub(super) anc: HashMap<Ix, HashSet<Ix>>,
    /// Whether `desc`/`anc` are in sync with `nodes`. `false` by default
    /// (`Graph::new()` starts dormant: links alone never activate the
    /// incremental path); set to `true` by [`Graph::try_rebuild_closure`], and by
    /// `link_weighted` only when the closure was already fresh; set to `false`
    /// by `unlink`/`remove_node`/`compact_ids` (constraint checks then fall
    /// back to on-the-fly reachability) and by serde deserialization (the
    /// flag comes back false; the maps carry only the empty per-node entries
    /// `add_node` inserts during the validated rebuild). Never rebuilt
    /// automatically — call
    /// [`Graph::try_rebuild_closure`] to restore the O(1) checks.
    pub(super) closure_valid: bool,
    /// Constraint-set marker (zero-sized).
    pub(super) _constraints: PhantomData<C>,
}

// Manual impls so no `C: Clone/Debug/Default` bound leaks into generic code.
impl<C: Constraints, N: NodeData<Ix> + Clone, E: Clone, Ix: IndexType> Clone
    for Graph<C, N, E, Ix>
{
    fn clone(&self) -> Self {
        Graph {
            nodes: self.nodes.clone(),
            adj: self.adj.clone(),
            weights: self.weights.clone(),
            desc: self.desc.clone(),
            anc: self.anc.clone(),
            closure_valid: self.closure_valid,
            _constraints: PhantomData,
        }
    }
}

impl<C: Constraints, N: NodeData<Ix> + fmt::Debug, E: fmt::Debug, Ix: IndexType> fmt::Debug
    for Graph<C, N, E, Ix>
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Graph")
            .field("nodes", &self.nodes)
            .field("weights", &self.weights)
            .finish()
    }
}

impl<C: Constraints, N: NodeData<Ix> + PartialEq, E: PartialEq, Ix: IndexType> PartialEq
    for Graph<C, N, E, Ix>
{
    fn eq(&self, other: &Self) -> bool {
        // `adj` is compared too: before chantier A2 the adjacency lived inside
        // the payloads, so `nodes == nodes` implicitly compared it.
        self.nodes == other.nodes && self.adj == other.adj && self.weights == other.weights
    }
}
impl<C: Constraints, N: NodeData<Ix> + PartialEq, E: PartialEq, Ix: IndexType> Eq
    for Graph<C, N, E, Ix>
{
}

#[cfg(test)]
impl<C: Constraints, N: NodeData<Ix> + PartialEq, E: PartialEq, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Test helper: full state equality, including the incremental closure
    /// maps and flag — comparing only nodes/weights would not catch a
    /// closure desynchronization. Used by the transaction atomicity tests.
    pub(crate) fn state_eq(&self, other: &Self) -> bool {
        self.nodes == other.nodes
            && self.adj == other.adj // chantier A2 (note 126): adjacency compared too
            && self.weights == other.weights
            && self.desc == other.desc
            && self.anc == other.anc
            && self.closure_valid == other.closure_valid
    }
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Default for Graph<C, N, E, Ix> {
    fn default() -> Self {
        Graph {
            nodes: HashMap::new(),
            adj: HashMap::new(),
            weights: HashMap::new(),
            desc: HashMap::new(),
            anc: HashMap::new(),
            closure_valid: false,
            _constraints: PhantomData,
        }
    }
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Create an empty graph.
    pub fn new() -> Self {
        Graph::default()
    }

    /// Adds a node to the graph.
    ///
    /// **The incremental closure is invalidated** (`closure_valid = false`)
    /// before any insertion or replacement: a fresh node reaches nothing,
    /// but a *replaced* id resets its payload and adjacency without updating
    /// the neighbours' backlinks (documented low-level behavior, P1 debt) —
    /// the closure maps can no longer be trusted, so queries fall back to
    /// on-the-fly reachability until an explicit
    /// [`Graph::try_rebuild_closure`].
    ///
    /// Note: a node with an already-present id is **silently replaced**
    /// (payload and adjacency lists included) without updating the neighbours'
    /// backlinks, which can leave the graph incoherent. For validated
    /// insertion (duplicate id and pre-filled adjacency refused, graph
    /// unchanged on error), use [`Graph::try_add_node`].
    pub fn add_node(&mut self, node: N) {
        // Conservative invalidation (plan P0 MR 2): any add_node may
        // desynchronize the closure maps (replacement case), so the flag
        // goes false before the insertion. On a dormant closure this is a
        // no-op cost.
        self.closure_valid = false;
        let id = node.id();
        self.nodes.insert(id, node);
        // Dense adjacency invariant (chantier A2, note 126): every id in
        // `nodes` gets an `adj` entry (empty for a fresh node; a replaced id
        // keeps no stale links — documented low-level behavior, same as the
        // payload replacement above).
        self.adj.insert(id, Adj::default());
        // keep the incremental closure aligned (a fresh node reaches nothing
        // and is reached by nothing yet)
        self.desc.insert(id, HashSet::new());
        self.anc.insert(id, HashSet::new());
    }

    /// Validated node insertion (P1 chantier A1, note 116).
    ///
    /// Refuses a **duplicate id**, leaving the graph **strictly unchanged** →
    /// [`ValidationError::DuplicateId`]. (Since chantier A2 the payload no
    /// longer carries adjacency, so the former `UnexpectedAdjacency` check is
    /// vacuous: adjacency is built through the validated link operations
    /// only.)
    ///
    /// On success, delegates to [`Graph::add_node`] (conservative closure
    /// invalidation included). [`Graph::add_node`] remains available as the
    /// documented low-level path.
    pub fn try_add_node(&mut self, node: N) -> Result<(), ValidationError<Ix>> {
        let id = node.id();
        if self.nodes.contains_key(&id) {
            return Err(ValidationError::DuplicateId(id));
        }
        self.add_node(node);
        Ok(())
    }

    /// Checks whether adding `origin -> dest` keeps the graph valid under
    /// its constraint set `C` (no cycle, no diamond, …, link does not already
    /// exist). Structural checks are delegated to [`Constraints::check_link`];
    /// domain rules such as "date nodes stay rooted" are opt-in via
    /// [`crate::constraints::DateRooted`].
    pub fn validate_new_link(&self, origin: Ix, dest: Ix) -> Result<(), LinkError<Ix>> {
        if !self.nodes.contains_key(&origin) || !self.nodes.contains_key(&dest) {
            return Err(LinkError::NodeNotFound(
                if !self.nodes.contains_key(&origin) {
                    origin
                } else {
                    dest
                },
            ));
        }
        if origin == dest {
            return Err(LinkError::SelfLoop);
        }
        if self.has_child(origin, dest) {
            return Err(LinkError::AlreadyExists);
        }

        // Constraint-specific checks on the graph *without* the tentative edge
        // (local reachability tests — no per-link clone of the whole graph).
        // Cycle always; diamond only under the strict multitree constraints;
        // date-node rule only under DateRooted.
        C::check_link(self, origin, dest)
    }

    /// Creates a directed link origin -> dest with the default edge weight
    /// (`E::default()`) if the graph stays valid.
    pub fn link(&mut self, origin: Ix, dest: Ix) -> Result<(), LinkError<Ix>>
    where
        N: Clone,
        E: Clone + Default,
    {
        self.link_weighted(origin, dest, E::default())
    }

    /// Creates a directed link origin -> dest carrying the weight `weight`
    /// if the graph stays valid. The weight is stored alongside the link and
    /// readable with [`Graph::edge_weight`].
    ///
    /// When the `unchecked` feature is enabled, constraint validation
    /// (cycle/diamond checks via `Constraints::check_link`) is skipped for
    /// performance. Basic sanity checks (node existence, self-loop, duplicate)
    /// are always preserved.
    pub fn link_weighted(&mut self, origin: Ix, dest: Ix, weight: E) -> Result<(), LinkError<Ix>>
    where
        N: Clone,
        E: Clone,
    {
        // Basic sanity checks — always performed, even with `unchecked`
        if !self.nodes.contains_key(&origin) || !self.nodes.contains_key(&dest) {
            return Err(LinkError::NodeNotFound(
                if !self.nodes.contains_key(&origin) {
                    origin
                } else {
                    dest
                },
            ));
        }
        if origin == dest {
            return Err(LinkError::SelfLoop);
        }
        if self.has_child(origin, dest) {
            return Err(LinkError::AlreadyExists);
        }

        // Constraint validation — skipped when `unchecked` feature is active
        #[cfg(not(feature = "unchecked"))]
        C::check_link(self, origin, dest)?;

        // Node existence is guaranteed by the NodeNotFound check above
        // (always performed, even with `unchecked`) and `check_link` takes
        // `&self`, so these adjacency updates cannot fail. Written with
        // let-else instead of `expect()` so the crate-wide
        // `expect_used = "deny"` lint holds (F7, MR-4): the else branches
        // are unreachable defense-in-depth and return the error instead of
        // panicking. Chantier A2 (note 126): adjacency lives in `self.adj`.
        let Some(origin_adj) = self.adj.get_mut(&origin) else {
            return Err(LinkError::NodeNotFound(origin));
        };
        origin_adj.children.push(dest);
        let Some(dest_adj) = self.adj.get_mut(&dest) else {
            return Err(LinkError::NodeNotFound(dest));
        };
        dest_adj.parents.push(origin);
        self.weights.insert((origin, dest), weight);
        // Closure update is also skipped with `unchecked` — it's the dominant
        // cost during build. The closure is NOT rebuilt lazily on first query:
        // it stays stale until an explicit `try_rebuild_closure()` call, and
        // queries fall back to on-the-fly reachability in the meantime.
        #[cfg(not(feature = "unchecked"))]
        if self.update_closure_on_link(origin, dest) {
            self.closure_valid = true;
        }
        #[cfg(feature = "unchecked")]
        {
            // Mark closure as stale — restored only by an explicit
            // `try_rebuild_closure()` call.
            self.closure_valid = false;
        }
        Ok(())
    }

    /// Crate-private raw link application, WITHOUT any validation and WITHOUT
    /// closure update: inserts the child/parent backlinks and the weight.
    /// Used by [`crate::builder::GraphBuilder`], which checks endpoints and
    /// guarantees validity via `validate_global()` before exposing the graph.
    /// The closure is left untouched (phase-0 decision: dormant by default;
    /// the builder rebuilds it explicitly on opt-in). Never pub.
    pub(crate) fn apply_link_raw(&mut self, origin: Ix, dest: Ix, weight: E) {
        // Chantier A2 (note 126): raw adjacency mutation on `self.adj`.
        if let Some(o) = self.adj.get_mut(&origin) {
            o.children.push(dest);
        }
        if let Some(d) = self.adj.get_mut(&dest) {
            d.parents.push(origin);
        }
        self.weights.insert((origin, dest), weight);
    }

    /// Removes an existing directed link (and its weight).
    ///
    /// Never panics, including on an incoherent graph (e.g. a dangling
    /// adjacency created through the documented `get_mut` bypass): unknown
    /// endpoints are reported as [`LinkError::NodeNotFound`] and an absent
    /// link as [`LinkError::NotFound`].
    pub fn unlink(&mut self, origin: Ix, dest: Ix) -> Result<(), LinkError<Ix>> {
        if !self.nodes.contains_key(&origin) {
            return Err(LinkError::NodeNotFound(origin));
        }
        if !self.nodes.contains_key(&dest) {
            return Err(LinkError::NodeNotFound(dest));
        }
        if !self.has_child(origin, dest) {
            return Err(LinkError::NotFound);
        }
        // Endpoints exist and the link is present: the removals below
        // cannot fail. A one-sided (asymmetric) adjacency is still cleaned
        // on both sides when present. Chantier A2: adjacency lives in `self.adj`.
        if let Some(o) = self.adj.get_mut(&origin) {
            o.children.retain(|&c| c != dest);
        }
        if let Some(d) = self.adj.get_mut(&dest) {
            d.parents.retain(|&p| p != origin);
        }
        self.weights.remove(&(origin, dest));
        self.closure_valid = false; // closure now stale; checks fall back
        Ok(())
    }

    /// Removes a node and all its incident links (incoming and outgoing),
    /// together with their edge weights. Returns the removed payload.
    ///
    /// Node ids are **stable**: the remaining nodes keep their ids (holes are
    /// left behind, like petgraph's `StableGraph`), so external references to
    /// other nodes stay valid. Call [`Graph::compact_ids`] afterwards to
    /// renumber densely if needed.
    ///
    /// Removing a node can never create a cycle or a diamond (the remaining
    /// links are a subset of the previous ones), so the constraints
    /// (`Multitree`, `Dag`, …) stay satisfied without re-validation.
    ///
    /// # Errors
    /// `LinkError::NodeNotFound` if `id` is not in the graph.
    pub fn remove_node(&mut self, id: Ix) -> Result<N, LinkError<Ix>> {
        let node = self.nodes.remove(&id).ok_or(LinkError::NodeNotFound(id))?;
        // Chantier A2: the removed node's adjacency is taken from `self.adj`
        // (dense invariant); `unwrap_or_default` keeps the old never-panic
        // contract on an incoherent graph missing the entry.
        let adj = self.adj.remove(&id).unwrap_or_default();
        for &p in &adj.parents {
            if let Some(parent_adj) = self.adj.get_mut(&p) {
                parent_adj.children.retain(|&c| c != id);
            }
            self.weights.remove(&(p, id));
        }
        for &c in &adj.children {
            if let Some(child_adj) = self.adj.get_mut(&c) {
                child_adj.parents.retain(|&p| p != id);
            }
            self.weights.remove(&(id, c));
        }
        self.desc.remove(&id);
        self.anc.remove(&id);
        self.closure_valid = false; // closure now stale; checks fall back
        Ok(node)
    }

    /// Renumbers all node ids densely to `0..n` (in ascending order of the
    /// current ids), remapping adjacency lists and edge weights accordingly.
    /// Returns the old -> new id map.
    ///
    /// This is the optional counterpart of the stable ids kept by
    /// [`Graph::remove_node`]: call it when holes have accumulated and a
    /// compact `0..n` range is wanted (e.g. before serializing or exporting).
    ///
    /// On an incoherent graph (e.g. deserialized without validation), links
    /// pointing to unknown ids and weights with unknown endpoints are
    /// **dropped** rather than panicking. The renumbered structures are
    /// built in local maps and swapped into `self` only once complete, so an
    /// incoherent input can never leave the graph half-renumbered.
    #[must_use]
    pub fn compact_ids(&mut self) -> HashMap<Ix, Ix> {
        let mut old_ids: Vec<Ix> = self.nodes.keys().copied().collect();
        old_ids.sort_unstable();
        let map: HashMap<Ix, Ix> = old_ids
            .iter()
            .enumerate()
            .map(|(i, &old)| (old, Ix::from_usize(i)))
            .collect();
        let old_nodes = std::mem::take(&mut self.nodes);
        let old_adj = std::mem::take(&mut self.adj);
        let old_weights = std::mem::take(&mut self.weights);
        // Built locally, swapped into self only at the end (see doc above).
        let mut new_nodes: HashMap<Ix, N> = HashMap::with_capacity(old_nodes.len());
        let mut new_adj: HashMap<Ix, Adj<Ix>> = HashMap::with_capacity(old_adj.len());
        let mut new_weights: HashMap<(Ix, Ix), E> = HashMap::with_capacity(old_weights.len());
        for (old, mut node) in old_nodes {
            let Some(&new) = map.get(&old) else {
                continue; // unreachable: old comes from the map's own keys
            };
            node.set_id(new);
            new_nodes.insert(new, node);
        }
        // Chantier A2: adjacency is remapped here (it lives in `self.adj`).
        // Vec insertion order is preserved; dangling ids are dropped exactly
        // as the historical payload-based code did.
        for (old, a) in old_adj {
            let Some(&new) = map.get(&old) else {
                continue; // unreachable: same dense-invariant keys as `nodes`
            };
            let mut na = Adj::default();
            for p in a.parents {
                // get(), not indexing: a dangling parent id is dropped
                if let Some(&np) = map.get(&p) {
                    na.parents.push(np);
                }
            }
            for c in a.children {
                // get(), not indexing: a dangling child id is dropped
                if let Some(&nc) = map.get(&c) {
                    na.children.push(nc);
                }
            }
            new_adj.insert(new, na);
        }
        for ((o, d), w) in old_weights {
            // get(), not indexing: an orphan weight is dropped
            if let (Some(&no), Some(&nd)) = (map.get(&o), map.get(&d)) {
                new_weights.insert((no, nd), w);
            }
        }
        self.nodes = new_nodes;
        self.adj = new_adj;
        self.weights = new_weights;
        self.closure_valid = false; // ids changed: closure stale
        map
    }

    /// Strict variant of [`Graph::compact_ids`]: refuses incoherent input
    /// with a structured [`ValidationError`] instead of silently dropping
    /// dangling adjacency references and weights with unknown endpoints.
    /// On coherent graphs the behaviour is identical to
    /// [`Graph::compact_ids`].
    ///
    /// # Errors
    /// [`ValidationError::DanglingLink`] or [`ValidationError::OrphanWeight`]
    /// on the first incoherence found (deterministic order).
    pub fn try_compact_ids(&mut self) -> Result<HashMap<Ix, Ix>, ValidationError<Ix>> {
        if let Some(err) = crate::validation::first_dropped_by_compact_ids(self) {
            return Err(err);
        }
        Ok(self.compact_ids())
    }
}

#[cfg(all(test, feature = "unchecked"))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod unchecked_tests {
    use super::super::*;
    use super::*;

    #[test]
    fn unchecked_allows_diamond() {
        // With `unchecked`, diamond detection is skipped
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "root"));
        g.add_node(Node::new(2, "a"));
        g.add_node(Node::new(3, "b"));
        g.add_node(Node::new(4, "leaf"));
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        g.link(2, 4).unwrap();
        // This would be rejected without `unchecked` (diamond in strict multitree)
        g.link(3, 4).unwrap();
        // Verify the diamond exists
        assert!(g.has_diamond());
    }

    #[test]
    fn unchecked_still_checks_node_existence() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "a"));
        // Node 99 doesn't exist — should still error
        assert!(g.link(1, 99).is_err());
        assert!(g.link(99, 1).is_err());
    }

    #[test]
    fn unchecked_still_checks_self_loop() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "a"));
        assert!(g.link(1, 1).is_err());
    }

    #[test]
    fn unchecked_still_checks_duplicate() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "a"));
        g.add_node(Node::new(2, "b"));
        g.link(1, 2).unwrap();
        // Duplicate link should still error
        assert!(g.link(1, 2).is_err());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod try_compact_ids_tests {
    //! Unit tests for `try_compact_ids` (phase 3): the orphan-weight case is
    //! not constructible through the public API (weights are private and
    //! JSON cannot carry tuple keys), hence struct literals here, like the
    //! hardening tests.
    use super::super::*;
    use super::*;
    use crate::constraints::Dag;

    /// Chantier A2 (note 126): fixture helper returns `(payload, adjacency)`;
    /// `graph` splits the map into the private `nodes`/`adj` fields.
    fn node(id: i64, parents: Vec<i64>, children: Vec<i64>) -> (Node, Adj<i64>) {
        (Node::new(id, format!("n{id}")), Adj { parents, children })
    }

    fn graph(
        nodes: HashMap<i64, (Node, Adj<i64>)>,
        weights: HashMap<(i64, i64), f64>,
    ) -> Graph<Dag, Node, f64> {
        let mut adj = HashMap::new();
        let nodes = nodes
            .into_iter()
            .map(|(k, (n, a))| {
                adj.insert(k, a);
                (k, n)
            })
            .collect();
        Graph {
            nodes,
            adj,
            weights,
            desc: HashMap::new(),
            anc: HashMap::new(),
            closure_valid: false,
            _constraints: PhantomData,
        }
    }

    #[test]
    fn strict_refuses_orphan_weight_with_unknown_endpoint() {
        // Weight (1, 99): endpoint 99 unknown — compact_ids would drop it.
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![2]));
        nodes.insert(2, node(2, vec![1], vec![]));
        let mut weights = HashMap::new();
        weights.insert((1, 2), 1.0);
        weights.insert((1, 99), 2.0);
        let mut g = graph(nodes, weights);
        assert!(matches!(
            g.try_compact_ids(),
            Err(ValidationError::OrphanWeight { from: 1, to: 99 })
        ));
        // Strict refusal left the graph untouched.
        assert_eq!(g.weights().len(), 2);
        // The plain variant still drops it silently (documented behavior).
        let mut h = g.clone();
        let _ = h.compact_ids();
        assert_eq!(h.weights().len(), 1);
        assert!(h.edge_weight(0, 1).is_some());
    }

    #[test]
    fn strict_refuses_dangling_reference() {
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![2, 99]));
        nodes.insert(2, node(2, vec![1], vec![]));
        let mut g = graph(nodes, HashMap::new());
        assert!(matches!(
            g.try_compact_ids(),
            Err(ValidationError::DanglingLink { from: 1, to: 99 })
        ));
    }

    #[test]
    fn strict_matches_plain_on_coherent_graph() {
        let mut nodes = HashMap::new();
        nodes.insert(10, node(10, vec![], vec![20]));
        nodes.insert(20, node(20, vec![10], vec![30]));
        nodes.insert(30, node(30, vec![20], vec![]));
        let mut weights = HashMap::new();
        weights.insert((10, 20), 1.5);
        weights.insert((20, 30), 2.5);
        let mut g = graph(nodes, weights);
        let mut h = g.clone();
        let map_strict = g.try_compact_ids().unwrap();
        let map_plain = h.compact_ids();
        assert_eq!(map_strict, map_plain);
        assert!(g.state_eq(&h));
        assert_eq!(g.edge_weight(0, 1), Some(&1.5));
        assert_eq!(g.edge_weight(1, 2), Some(&2.5));
    }

    /// Chain 1 -> 2 -> ... -> n built through the public API.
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

    /// Moved from tests/transaction.rs (chantier A2, arbitrage #5): the
    /// dangling-reference fixture needs the crate-internal raw adjacency
    /// bypass `adj_mut_raw`.
    #[test]
    fn try_compact_ids_refuses_incoherent_input_and_matches_compact_ids_otherwise() {
        // Coherent graph: identical behaviour to compact_ids.
        let mut g = chain(3);
        g.remove_node(2).unwrap(); // holes: ids 1, 3
        let mut h = g.clone();
        let map_strict = g.try_compact_ids().unwrap();
        let map_plain = h.compact_ids();
        assert_eq!(map_strict, map_plain);
        assert_eq!(g.nodes(), h.nodes());
        assert_eq!(g.all_ids(), vec![0, 1]);

        // Dangling reference (raw adjacency bypass): strict refuses with a
        // structured error; the plain variant still drops silently
        // (documented behavior).
        let mut g = chain(2);
        g.adj_mut_raw(1).unwrap().children.push(99);
        assert!(matches!(
            g.try_compact_ids(),
            Err(ValidationError::DanglingLink { from: 1, to: 99 })
        ));
        let mut h = chain(2);
        h.adj_mut_raw(1).unwrap().children.push(99);
        let _ = h.compact_ids();
        assert!(!h.has_child(0, 99));
        // The strict refusal left the graph untouched.
        assert!(g.has_child(1, 99));
    }
}
