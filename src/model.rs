//! In-memory multitree: nodes, directed links, validation and status
//! propagation. Mirrors the `multitree` package of the Go original.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;
use std::marker::PhantomData;

use crate::constraints::{Constraints, GlobalConstraints, Multitree, UniquePath};
#[cfg(feature = "dates")]
use crate::date::{self, parse_date};
use crate::index::IndexType;
use crate::traversal::Dir;
use crate::validation::ValidationError;

/// Node identifier (database primary key).
/// Historical alias: the default node id type (`i64`).
/// Kept for backward compatibility — `Graph`s 4th parameter `Ix` defaults to it.
pub type NodeId = i64;

/// Number of hours the "day" of a date node starts after midnight.
/// Kept identical to the Go original (4 A.M.), used for the `[*]` marker.
pub const DAY_START_OFFSET_HOURS: i64 = 4;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
/// A task node of the multitree.
///
/// The payload carries **no adjacency** since chantier A2 (note 126): the
/// `parents`/`children` lists live in [`Graph`] (field `adj`), mutated only
/// through the validated link operations ([`Graph::link`], [`Graph::unlink`]).
/// Read them with [`Graph::parents`] / [`Graph::children`].
pub struct Node<Ix: IndexType = i64> {
    /// Unique node identifier.
    pub id: Ix,
    /// Display name (not a `YYYY-MM-DD` date unless root date node).
    pub name: String,
    /// Optional short alias.
    pub alias: Option<String>,
    /// Creation time (Unix seconds).
    pub created: i64,
    /// Completion time (Unix seconds), `None` if not completed.
    pub completed: Option<i64>,
}

impl<Ix: IndexType> Node<Ix> {
    /// Create a node with the given id and name (no links yet).
    pub fn new(id: Ix, name: impl Into<String>) -> Self {
        Node {
            id,
            name: name.into(),
            alias: None,
            created: 0,
            completed: None,
        }
    }

    /// Whether the node is completed.
    pub fn is_completed(&self) -> bool {
        self.completed.is_some()
    }

    /// True if the node was completed on the given `YYYY-MM-DD` date, where
    /// the day starts at `DAY_START_OFFSET_HOURS` A.M. local time.
    ///
    /// Only available with the `dates` feature (needs the `time` crate for
    /// day-bound computation).
    ///
    /// Fail-closed (P1 MR 2, plan note 111): propagates
    /// [`date::DateError::LocalOffsetUnavailable`] when the OS cannot provide
    /// the local offset, instead of silently falling back to UTC, and
    /// [`date::DateError::DayBoundsOutOfRange`] on extreme date/offset
    /// (MR date-panics, backlog note 119 F2) instead of panicking. An
    /// unparseable `date` string still yields `Ok(false)` (not completed on
    /// an unknown day), unchanged.
    #[cfg(feature = "dates")]
    pub fn is_completed_on_date(
        &self,
        date: &str,
        offset_hours: i64,
    ) -> Result<bool, date::DateError> {
        let Some(completed) = self.completed else {
            return Ok(false);
        };
        let Some(day) = parse_date(date) else {
            return Ok(false);
        };
        let (start, end) = date::day_bounds(&day, offset_hours)?;
        Ok(completed >= start && completed < end)
    }
}

impl<Ix: IndexType> fmt::Display for Node<Ix> {
    /// Displays the node name (used e.g. by Graphviz DOT export via petgraph).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

/// Payload of a [`Graph`] node: the structural minimum a node type must
/// provide so that the graph algorithms (ancestry, LCA, traversal, hashing…)
/// can work on any payload. The default payload is the domain [`Node`]; a
/// general-purpose user can plug its own type (e.g. `Graph<Multitree, MyData>`)
/// by implementing this trait.
///
/// Since chantier A2 (note 126) the graph owns the adjacency lists itself
/// (field `Graph::adj`): the payload only carries the id and the domain
/// hooks. `link`/`unlink` mutate `Graph::adj` directly, which keeps the
/// constraint validation (`Constraints`) in control of every structural
/// change.
pub trait NodeData<Ix: IndexType = i64> {
    /// Unique node identifier.
    fn id(&self) -> Ix;
    /// Overwrite the node identifier (called by `Graph::compact_ids`, which
    /// renumbers ids densely; the storage key and `id()` must stay in sync).
    fn set_id(&mut self, id: Ix);
    /// Domain hook: `true` for nodes that must never receive a parent
    /// (date nodes). Only consulted by the opt-in
    /// [`crate::constraints::DateRooted`] constraint combinator.
    /// Default `false` for generic payloads.
    fn is_date_node(&self) -> bool {
        false
    }
    /// Hash the payload into the canonical-hash labelling. Default: hash
    /// nothing (structure-only hashing); [`Node`] hashes `(name, alias)`.
    fn label_hash<H: std::hash::Hasher>(&self, _state: &mut H) {}
}

impl<Ix: IndexType> NodeData<Ix> for Node<Ix> {
    fn id(&self) -> Ix {
        self.id
    }
    fn set_id(&mut self, id: Ix) {
        self.id = id;
    }
    fn is_date_node(&self) -> bool {
        is_date_name(&self.name)
    }
    fn label_hash<H: std::hash::Hasher>(&self, state: &mut H) {
        use std::hash::Hash;
        self.name.hash(state);
        self.alias.hash(state);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
/// Generic node wrapper: a user payload `T` stored together with its id, so
/// a custom payload does not have to implement [`NodeData`] by hand
/// (issue #82). Instead of
/// `struct Task { id: NodeId, /* domain fields */ }` plus a hand-written
/// `NodeData` impl, write `PayloadNode<Task>` and only define `Task` itself.
///
/// # Example
///
/// ```
/// use mirt_core::Multitree;
/// use mirt_core::model::{Graph, PayloadNode};
///
/// let mut g: Graph<Multitree, PayloadNode<String>> = Graph::new();
/// g.add_node(PayloadNode::new(1, "root".to_string()));
/// g.add_node(PayloadNode::new(2, "child".to_string()));
/// g.link(1, 2).unwrap();
///
/// let child = g.get(2).unwrap();
/// assert_eq!(child.payload(), "child");
/// assert_eq!(child.len(), 5); // `Deref` to the payload: `String::len`
/// assert_eq!(g.parents(2), &[1]);
/// ```
///
/// `PayloadNode` implements [`NodeData<Ix>`], so it plugs directly into
/// [`Graph<C, N, E, Ix>`](Graph) as the node payload `N`, with any constraint
/// set and any edge weight type. The payload carries no adjacency since
/// chantier A2 (note 126): the graph owns the adjacency lists (field
/// `Graph::adj`) and mutates them only through the validated
/// [`Graph::link`] / [`Graph::unlink`] operations — read them with
/// [`Graph::parents`] / [`Graph::children`].
///
/// Two `NodeData` hooks keep their default behaviour, on purpose:
///
/// - [`NodeData::is_date_node`] returns `false`: a generic payload carries no
///   date semantics, so the opt-in [`crate::constraints::DateRooted`]
///   combinator treats every `PayloadNode` as a regular node. Use the domain
///   [`Node`] when date nodes matter.
/// - [`NodeData::label_hash`] hashes nothing: the canonical hash of a graph of
///   `PayloadNode`s is structure-only and does not depend on `T`. A
///   payload-sensitive hash requires a manual `NodeData` impl.
pub struct PayloadNode<T, Ix: IndexType = i64> {
    /// Unique node identifier.
    pub id: Ix,
    /// User payload. Private: read or mutate it through
    /// [`PayloadNode::payload`], [`PayloadNode::payload_mut`],
    /// [`PayloadNode::into_payload`], or the `Deref`/`DerefMut` impls.
    payload: T,
}

impl<T, Ix: IndexType> PayloadNode<T, Ix> {
    /// Create a node with the given id and payload (no links yet).
    pub fn new(id: Ix, payload: T) -> Self {
        PayloadNode { id, payload }
    }

    /// User payload, read-only.
    pub fn payload(&self) -> &T {
        &self.payload
    }

    /// Mutable access to the user payload (the id is untouched).
    pub fn payload_mut(&mut self) -> &mut T {
        &mut self.payload
    }

    /// Consume the node and return the user payload.
    pub fn into_payload(self) -> T {
        self.payload
    }
}

impl<T, Ix: IndexType> std::ops::Deref for PayloadNode<T, Ix> {
    type Target = T;

    /// Dereferences to the payload: fields and methods of `T` are reachable
    /// directly on the node (`node.len()` for a `String` payload). Inherent
    /// items of `PayloadNode` (`id`, `payload`, …) take precedence over
    /// same-named items of `T`.
    fn deref(&self) -> &T {
        &self.payload
    }
}

impl<T, Ix: IndexType> std::ops::DerefMut for PayloadNode<T, Ix> {
    /// Mutable dereference to the payload — see the [`Deref`](PayloadNode#impl-Deref-for-PayloadNode<T,Ix>)
    /// impl. Prefer [`PayloadNode::payload_mut`] to replace the payload as a
    /// whole.
    fn deref_mut(&mut self) -> &mut T {
        &mut self.payload
    }
}

impl<T, Ix: IndexType> NodeData<Ix> for PayloadNode<T, Ix> {
    fn id(&self) -> Ix {
        self.id
    }
    fn set_id(&mut self, id: Ix) {
        self.id = id;
    }
    // `is_date_node` and `label_hash` intentionally keep their trait defaults
    // (see the struct-level doc): a generic payload is never a date node and
    // the canonical hash stays structure-only.
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
/// Node completion status.
pub enum Status {
    /// All descendants completed.
    Completed,
    /// Some descendants completed.
    InProgress,
    /// No descendant completed.
    Inactive,
}

impl Status {
    /// as_str (see source).
    pub fn as_str(&self) -> &'static str {
        match self {
            Status::Completed => "completed",
            Status::InProgress => "in progress",
            Status::Inactive => "inactive",
        }
    }

    /// Render the status checkbox.
    pub fn checkbox(&self) -> &'static str {
        match self {
            Status::Completed => "[x]",
            Status::InProgress => "[~]",
            Status::Inactive => "[ ]",
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
/// Link validation error. `#[non_exhaustive]`: new variants may be added in
/// future releases without a major bump.
pub enum LinkError<Ix: IndexType = i64> {
    #[error("{}", "link already exists")]
    /// Link already exists.
    AlreadyExists,
    #[error("{}", "link would create a cycle")]
    /// The link would create a cycle.
    Cycle,
    #[error("{}", "link would create a diamond (multitree invariant)")]
    /// The link would create a diamond (two paths).
    Diamond,
    #[error("{}", "a date node cannot be unrooted")]
    /// A date node cannot lose its root status.
    CannotUnrootDateNode,
    #[error("{}", "self-link not allowed")]
    /// Self-link.
    SelfLoop,
    #[error("{}", "link not found")]
    /// Selector or node not found.
    NotFound,
    #[error("{}", format!("node not found: {}", .0))]
    /// A referenced node id does not exist in the graph.
    NodeNotFound(Ix),
    /// A link of a source graph has no entry in its weight table.
    /// Returned by the transformations that re-apply links with their
    /// weights ([`Graph::meld`], [`Graph::duplicate_subtree`]) instead of
    /// inventing a default weight or dropping the link.
    #[error("{}", format!("missing weight for link {} -> {}", .origin, .destination))]
    MissingWeight {
        /// Link origin (in the source graph's id space).
        origin: Ix,
        /// Link destination (in the source graph's id space).
        destination: Ix,
    },
    /// No fresh id can be allocated above the current maximum id.
    /// Returned by [`Graph::meld`] and [`Graph::duplicate_subtree`] when a
    /// fresh id is required but the id space is exhausted: the maximum id
    /// present equals the type's maximum, or is not representable as
    /// `usize` on this platform (exotic 32-bit targets with `i64`/`u64`
    /// ids). Fail-closed: the operation is refused and the graph is left
    /// unchanged (F8, vault note 119 — previously the fresh id collided
    /// with an existing id and silently replaced its node).
    #[error("{}", format!("no fresh id available above max id {}", .max_id))]
    IdSpaceExhausted {
        /// The maximum id present in the graph(s) at the time of the call.
        max_id: Ix,
    },
}

/// Error returned by [`Graph::all_topological_sorts`] when the enumeration
/// would exceed the caller's `limit` guard.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum TopologicalSortsError {
    /// More than `limit` topological sorts exist; enumeration stopped.
    #[error("{}", format!("more than {limit} topological sorts exist"))]
    LimitExceeded {
        /// The caller-provided guard that was exceeded.
        limit: usize,
    },
}

/// Error returned by [`Graph::contract_nodes`].
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum ContractError<Ix: IndexType = i64> {
    /// `keep` and `merge` are the same node.
    #[error("{}", format!("cannot contract node {:?} into itself", .0))]
    SameNode(Ix),
    /// A referenced node id does not exist in the graph.
    #[error("{}", format!("node not found: {:?}", .0))]
    NodeNotFound(Ix),
    /// The contraction would violate the graph's constraints (cycle,
    /// diamond, …) — the graph is left unchanged (atomic).
    #[error("{}", format!("contraction violates constraints: {}", .0))]
    InvalidLink(#[from] LinkError<Ix>),
}

/// Outcome of structural constraint classification (see
/// [`Graph::classify_constraints`]): which constraint set the graph's
/// structure satisfies, with a witness when it satisfies none strictly.
///
/// `#[non_exhaustive]`: new variants may be added in minor releases
/// (P1 API contract, plan note 111).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConstraintClass<Ix: IndexType = i64> {
    /// No directed cycle and no diamond (two distinct directed paths
    /// between the same pair of nodes): the structure satisfies the
    /// strict [`Multitree`] constraints. Disconnected structures
    /// (forests — several roots, each component a tree) classify as
    /// `Multitree`: the invariants are per component, connectivity is
    /// not required.
    Multitree,
    /// Acyclic, but contains at least one diamond: the structure
    /// satisfies [`crate::constraints::Dag`] constraints only.
    Dag {
        /// Witness: a pair `(a, b)` with two distinct directed paths
        /// from `a` to `b` (the smallest such pair found, deterministically).
        diamond: (Ix, Ix),
    },
    /// Contains a directed cycle: outside mirt's perimeter by design
    /// (route the data to a general graph library, e.g. petgraph —
    /// issue #7).
    Cyclic {
        /// Witness: the nodes of one detected cycle, in link order
        /// (`cycle[i] -> cycle[i+1]`, and `cycle[last] -> cycle[0]`).
        cycle: Vec<Ix>,
    },
}

/// Error returned by [`Graph::union`].
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum UnionError<Ix: IndexType = i64> {
    /// A node id is present in both graphs — `union` requires disjoint id
    /// sets (use [`Graph::meld`] for conflict-renaming merges).
    #[error("{}", format!("node id present in both graphs: {:?}", .0))]
    NodeIdConflict(Ix),
    /// A link of `other` violates the constraints once combined — the
    /// union is fail-closed (no partial result).
    #[error("{}", format!("union link violates constraints: {}", .0))]
    InvalidLink(#[from] LinkError<Ix>),
}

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
/// **fail-closed**: it rebuilds through the validated paths
/// (`try_add_node` + `link_weighted`), so any incoherent input (duplicate id,
/// link to an unknown id, cycle, diamond under `Multitree`, missing weight)
/// is refused with a structured error instead of being accepted as-is.
/// The incremental closure stays dormant after deserialization — call
/// [`Graph::try_rebuild_closure`] explicitly. `Serialize` is fail-closed
/// too: a link without a weight entry (incoherent graph) fails the
/// serialization instead of being silently dropped. Algorithms remain hardened
/// against incoherent graphs built through the documented low-level bypasses
/// (no panic on the audited paths; **not** a blanket guarantee — the audit is
/// path-by-path, and `get_mut` remains a documented low-level bypass).
pub struct Graph<C: Constraints = Multitree, N = Node, E = (), Ix: IndexType = i64> {
    /// Node storage. Private on purpose: mutating it directly would bypass link
    /// validation and could break the constraint invariants. Use `nodes()` to
    /// read, and `link`/`unlink`/`add_node` to modify.
    nodes: HashMap<Ix, N>,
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
    adj: HashMap<Ix, Adj<Ix>>,
    /// Edge weights, keyed by `(origin, dest)`. Private for the same reason as
    /// `nodes`; use `edge_weight`/`link_weighted`/`unlink`.
    weights: HashMap<(Ix, Ix), E>,
    /// Incremental transitive closure, forward: `desc[x]` = nodes reachable
    /// from `x`. Updated incrementally by `link_weighted` **only while
    /// `closure_valid` is true**; `unlink`/`remove_node`/`compact_ids` mark the
    /// closure stale without rebuilding it. Skipped by serde — after
    /// deserializing, call [`Graph::try_rebuild_closure`] (until then, constraint
    /// checks fall back to on-the-fly reachability).
    desc: HashMap<Ix, HashSet<Ix>>,
    /// Incremental transitive closure, backward: `anc[x]` = nodes that reach
    /// `x`. Same maintenance rules as `desc`.
    anc: HashMap<Ix, HashSet<Ix>>,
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
    closure_valid: bool,
    /// Constraint-set marker (zero-sized).
    _constraints: PhantomData<C>,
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

/// One link record of the serde v2 wire format: `{ "origin", "dest",
/// "weight" }`.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(bound(
    serialize = "E: serde::Serialize, Ix: serde::Serialize",
    deserialize = "E: serde::Deserialize<'de>, Ix: serde::Deserialize<'de>"
))]
struct LinkRecord<E, Ix> {
    /// Link origin.
    origin: Ix,
    /// Link destination.
    dest: Ix,
    /// Edge weight (carried by the link, so no separate weight table).
    weight: E,
}

/// Serde v2 wire format of [`Graph`] (chantier A2, note 126): `nodes` is a
/// map id -> payload (no adjacency in the payload) sorted by id, and `links`
/// is a sequence of `{ origin, dest, weight }` records sorted by
/// `(origin, dest)` — deterministic output (note 126 #5). The incremental
/// closure (`desc`/`anc`/`closure_valid`) is not serialized — it stays
/// dormant after an import until an explicit [`Graph::try_rebuild_closure`].
/// `Serialize` is fail-closed too: a link without a weight entry (incoherent
/// graph) fails the serialization instead of being silently dropped.
#[derive(serde::Deserialize)]
#[serde(bound(
    deserialize = "N: serde::Deserialize<'de>, E: serde::Deserialize<'de>, Ix: crate::index::IndexType + serde::Deserialize<'de>"
))]
struct GraphWire<N, E, Ix> {
    /// Node payloads keyed by id (adjacency excluded).
    nodes: HashMap<Ix, N>,
    /// Link records with their weights.
    links: Vec<LinkRecord<E, Ix>>,
}

/// Borrowed view serialized in place of [`GraphWire`] (no clone of payloads
/// or weights).
#[derive(serde::Serialize)]
#[serde(bound(
    serialize = "N: serde::Serialize, E: serde::Serialize, Ix: crate::index::IndexType + serde::Serialize"
))]
struct GraphWireRef<'a, N, E, Ix> {
    /// Node payloads keyed by id (adjacency excluded), sorted by id.
    nodes: std::collections::BTreeMap<Ix, &'a N>,
    /// Link records with borrowed weights, sorted by `(origin, dest)`.
    links: Vec<LinkRecord<&'a E, Ix>>,
}

/// Manual `Serialize` (serde v2, chantier A2): nodes map sorted by id +
/// links sorted by `(origin, dest)` — deterministic output (note 126 #5).
/// **Fail-closed**: a link without a weight entry (incoherent graph, only
/// constructible through the low-level bypasses) fails the whole
/// serialization with [`ValidationError::MissingWeight`] instead of silently
/// dropping the link.
impl<
    C: Constraints,
    N: NodeData<Ix> + serde::Serialize,
    E: serde::Serialize,
    Ix: IndexType + serde::Serialize,
> serde::Serialize for Graph<C, N, E, Ix>
{
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // Links come from the adjacency (the link source of truth), each with
        // its weight entry.
        let mut links: Vec<LinkRecord<&E, Ix>> = Vec::new();
        for &id in self.nodes.keys() {
            for &c in self.children(id) {
                let Some(w) = self.weights.get(&(id, c)) else {
                    return Err(serde::ser::Error::custom(
                        ValidationError::<Ix>::MissingWeight { from: id, to: c },
                    ));
                };
                links.push(LinkRecord {
                    origin: id,
                    dest: c,
                    weight: w,
                });
            }
        }
        links.sort_unstable_by_key(|l| (l.origin, l.dest));
        // Nodes sorted by id (BTreeMap): a plain HashMap iterates in random
        // order, which would make the output non-deterministic.
        let nodes: std::collections::BTreeMap<Ix, &N> =
            self.nodes.iter().map(|(id, n)| (*id, n)).collect();
        GraphWireRef { nodes, links }.serialize(serializer)
    }
}

/// Manual `Deserialize` (serde v2, chantier A2) — **fail-closed**: the graph is
/// rebuilt through the validated paths (`try_add_node` + `link_weighted`),
/// and the `parents` lists are derived from the `children` by `link_weighted`.
/// Any incoherent input (payload id ≠ map key, duplicate id, link to an
/// unknown id, duplicate link, cycle, diamond under `Multitree`, …) is
/// refused with a structured error; the closure stays dormant.
impl<'de, C, N, E, Ix> serde::Deserialize<'de> for Graph<C, N, E, Ix>
where
    C: Constraints,
    N: NodeData<Ix> + Clone + serde::Deserialize<'de>,
    E: Clone + serde::Deserialize<'de>,
    Ix: IndexType + serde::Deserialize<'de>,
{
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = GraphWire::<N, E, Ix>::deserialize(deserializer)?;
        let mut g = Graph::<C, N, E, Ix>::new();
        for (key, payload) in wire.nodes {
            if payload.id() != key {
                return Err(serde::de::Error::custom(ValidationError::NodeIdMismatch {
                    key,
                    id: payload.id(),
                }));
            }
            g.try_add_node(payload).map_err(serde::de::Error::custom)?;
        }
        for link in wire.links {
            g.link_weighted(link.origin, link.dest, link.weight)
                .map_err(serde::de::Error::custom)?;
        }
        Ok(g)
    }
}

/// Difference between two subtrees (see [`Graph::diff_subtrees`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SubtreeDiff<Ix: IndexType = i64> {
    /// Nodes only in the first subtree, sorted.
    pub only_a: Vec<Ix>,
    /// Nodes only in the second subtree, sorted.
    pub only_b: Vec<Ix>,
    /// Edges only in the first subtree, sorted.
    pub edges_only_a: Vec<(Ix, Ix)>,
    /// Edges only in the second subtree, sorted.
    pub edges_only_b: Vec<(Ix, Ix)>,
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Create an empty graph.
    pub fn new() -> Self {
        Graph::default()
    }

    /// Read-only access to the node map. Do not mutate through this reference
    /// in ways that would bypass link validation (see `link`/`unlink`).
    pub fn nodes(&self) -> &HashMap<Ix, N> {
        &self.nodes
    }

    /// Read-only access to the edge weights, keyed by `(origin, dest)`.
    pub fn weights(&self) -> &HashMap<(Ix, Ix), E> {
        &self.weights
    }

    /// Weight of the `origin -> dest` link, if the link exists.
    #[must_use]
    pub fn edge_weight(&self, origin: Ix, dest: Ix) -> Option<&E> {
        self.weights.get(&(origin, dest))
    }

    /// Mutable access to the weight of the `origin -> dest` link, if it exists.
    /// Allows in-place weight updates without unlink/relink.
    ///
    /// Equivalent to petgraph's `edge_weight_mut`.
    pub fn edge_weight_mut(&mut self, origin: Ix, dest: Ix) -> Option<&mut E> {
        self.weights.get_mut(&(origin, dest))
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

    /// True when the incremental closure maps are in sync with `nodes`.
    pub(crate) fn closure_fresh(&self) -> bool {
        self.closure_valid
    }

    /// Rebuild the full transitive closure (`desc`/`anc`) from scratch,
    /// **fail-closed**: the graph is validated first, and the closure is
    /// marked fresh only after a complete success.
    ///
    /// O(V·(V+E)) plus the validation cost. **Never called automatically**:
    /// `unlink`/`remove_node`/`compact_ids`/`add_node`/`get_mut` only mark
    /// the closure stale, and `Graph::new()` starts dormant — call this
    /// explicitly after those operations, after deserializing a graph (the
    /// closure fields are `#[serde(skip)]`), or whenever the O(1) checks are
    /// wanted; until then, constraint checks fall back to on-the-fly
    /// reachability.
    ///
    /// **Fail-closed contract** (plan P0 MR 2, replaces the old infallible
    /// `rebuild_closure`): on an incoherent or constraint-violating graph,
    /// the error is returned and the closure stays **stale** — no partial or
    /// wrongly-fresh state is ever exposed. The maps are built in local
    /// variables and assigned only after the validation and the construction
    /// both succeed.
    ///
    /// # Errors
    /// [`ValidationError`] from [`Graph::validate_global`] (first violation,
    /// deterministic witness). The closure flag is left `false`.
    pub fn try_rebuild_closure(&mut self) -> Result<(), ValidationError<Ix>>
    where
        C: GlobalConstraints,
    {
        // 1. The closure is stale during the whole operation.
        self.closure_valid = false;
        // 2. Validate first: an incoherent graph never gets a fresh closure.
        self.validate_global()?;
        // 3. Build the maps in LOCAL variables...
        let mut desc: HashMap<Ix, HashSet<Ix>> = HashMap::with_capacity(self.nodes.len());
        let mut anc: HashMap<Ix, HashSet<Ix>> = HashMap::with_capacity(self.nodes.len());
        for &id in self.nodes.keys() {
            // forward BFS from id — MR-6a (note 119 G2): shared helper, now
            // reading the adjacency from `Graph::adj` (chantier A2)
            let out = self.bfs_reachable_set(id, Dir::Out);
            desc.insert(id, out);
            anc.insert(id, HashSet::new());
        }
        for (&id, d) in &desc {
            for &y in d {
                if let Some(a) = anc.get_mut(&y) {
                    a.insert(id);
                }
            }
        }
        // 4. ...and assign them only now, marking the closure fresh.
        self.desc = desc;
        self.anc = anc;
        self.closure_valid = true;
        Ok(())
    }

    /// `true` if `a` reaches `b` by a directed path (a != b). Uses the
    /// incremental closure when fresh, on-the-fly reachability otherwise.
    pub(crate) fn reaches(&self, a: Ix, b: Ix) -> bool {
        if a == b {
            return false;
        }
        if self.closure_fresh() {
            self.desc.get(&a).is_some_and(|s| s.contains(&b))
        } else {
            self.reachable(a, b)
        }
    }

    /// `true` if adding the edge `u -> v` would create a diamond (two distinct
    /// directed paths between some pair). Pre-add graph is a multitree, so any
    /// new diamond uses the new edge once: some `a` in `{u} ∪ ancestors(u)`
    /// must already reach some `b` in `{v} ∪ descendants(v)` (then
    /// a⇝u→v⇝b and a⇝b are two paths). Uses the incremental closure when
    /// fresh, on-the-fly sets otherwise.
    pub(crate) fn link_creates_diamond(&self, u: Ix, v: Ix) -> bool {
        // Disjoint-ancestor rule — the same rule as
        // `disjoint_ancestors_diamond` (diamond step of `classify_structure`),
        // specialized to a tentative edge on the pre-add graph: adding
        // u -> v creates a diamond iff some a ∈ {u} ∪ ancestors(u) already
        // reaches some b ∈ {v} ∪ descendants(v) (then a⇝u→v⇝b and a⇝b are
        // two distinct paths). P6 (lot 20, constat 3): the scan is written
        // once; only the descendant-set accessor differs between the fresh
        // incremental closure (hash-set lookup) and the on-the-fly BFS
        // fallback. The boolean result is order-independent (`any`).
        let fresh = self.closure_fresh();
        let empty: HashSet<Ix> = HashSet::new();
        let mut b_set: HashSet<Ix> = if fresh {
            self.desc.get(&v).unwrap_or(&empty).clone()
        } else {
            self.descendant_ids(v).into_iter().collect()
        };
        b_set.insert(v);
        let a_list: Vec<Ix> = if fresh {
            let mut a = self.anc.get(&u).unwrap_or(&empty).clone();
            a.insert(u);
            a.into_iter().collect()
        } else {
            let mut a = self.ancestor_ids(u);
            a.push(u);
            a
        };
        a_list.iter().any(|a| {
            if fresh {
                self.desc
                    .get(a)
                    .unwrap_or(&empty)
                    .iter()
                    .any(|b| b_set.contains(b))
            } else {
                self.descendant_ids(*a).iter().any(|b| b_set.contains(b))
            }
        })
    }

    /// Get a node by id.
    pub fn get(&self, id: Ix) -> Option<&N> {
        self.nodes.get(&id)
    }

    /// Get a mutable node by id.
    ///
    /// **Deprecated** (P1 chantier A1, note 116 — doc-level deprecation,
    /// transition douce) : low-level **payload-only** bypass. Since chantier
    /// A2 (note 126) the adjacency lives in the graph (field `adj`), so the
    /// returned payload no longer exposes any structural mutator — it can only
    /// edit the payload. Use the validated operations ([`Graph::link`],
    /// [`Graph::unlink`], [`Graph::try_add_node`]) for structure, and the
    /// dedicated payload-mutation API (chantier A3, `update_payload`, which
    /// preserves the closure) for payload-only edits.
    ///
    /// **Deprecated low-level access** (A3-3, arbitrage note 126 #4):
    /// **the incremental closure is still invalidated conservatively before
    /// returning the reference**, even though the mutation is now
    /// payload-only: the flag can no longer be trusted, and queries fall back
    /// to on-the-fly reachability until an explicit
    /// [`Graph::try_rebuild_closure`]. Use [`Graph::update_payload`] for
    /// payload-only edits — it preserves the closure.
    #[deprecated(
        since = "0.18.0",
        note = "use `Graph::update_payload` for payload edits — it preserves the incremental closure; `get_mut` remains available as a low-level bypass that conservatively invalidates the closure"
    )]
    pub fn get_mut(&mut self, id: Ix) -> Option<&mut N> {
        // Conservative invalidation (plan P0 MR 2): the caller may mutate
        // structure through the returned reference, so the closure maps can
        // no longer be authoritative.
        self.closure_valid = false;
        self.nodes.get_mut(&id)
    }

    /// Apply `update` to the payload of node `id`, **preserving the
    /// incremental closure** (chantier A3, arbitrage mainteneur 2026-12-30
    /// note 126 #3 — replaces [`Graph::get_mut`] for payload edits).
    ///
    /// The structure is untouched (post-A2 a payload exposes no structural
    /// mutator anyway), so the reachability closure stays authoritative:
    /// unlike [`Graph::get_mut`], this does **not** set `closure_valid` to
    /// false, and subsequent reachability queries keep their O(1) closure
    /// lookup instead of falling back to on-the-fly BFS.
    ///
    /// Fail-closed on unknown id: returns [`LinkError::NodeNotFound`] and
    /// changes nothing. Never panics.
    ///
    /// Note: if the payload's [`NodeData::label_hash`] changes,
    /// [`Graph::canonical_hash`] changes accordingly (documented contract) —
    /// the *structural* closure is unaffected.
    ///
    /// Note: calling `NodeData::set_id` inside `update` desynchronizes the
    /// storage key from the payload id (`ValidationError::NodeIdMismatch`,
    /// caught by `validate_structure`) — the adjacency is untouched, so the
    /// structural closure remains valid.
    pub fn update_payload(
        &mut self,
        id: Ix,
        update: impl FnOnce(&mut N),
    ) -> Result<(), LinkError<Ix>> {
        let Some(n) = self.nodes.get_mut(&id) else {
            return Err(LinkError::NodeNotFound(id));
        };
        update(n);
        // Structure unchanged → the incremental closure stays authoritative.
        // Deliberately NO `self.closure_valid = false` here (contrast with
        // [`Graph::get_mut`], arbitrage note 126 #3).
        Ok(())
    }

    /// Child ids (outgoing links) of `id`, in insertion order. Read-only;
    /// returns an empty slice for an unknown id (never panics). This is the
    /// chantier A2 (note 126) replacement for `g.get(id).children()`: the
    /// adjacency now lives in the graph, not in the payload.
    #[must_use]
    pub fn children(&self, id: Ix) -> &[Ix] {
        self.adj.get(&id).map_or(&[], |a| a.children.as_slice())
    }

    /// Read-only crate-internal access to the whole adjacency map.
    /// **Low-level** (chantier A3, lot A3-1, arbitrage mainteneur
    /// 2026-12-30 « cache local des slices ») : lets validation code and hot
    /// loops bind/iterate entries directly instead of paying one
    /// `HashMap::get` per id through [`Graph::children`]/[`Graph::parents`].
    /// Dense invariant: keys are exactly the graph's node ids (one entry per
    /// node, maintained by construction — same key set as `nodes`).
    /// Read-only; mutation stays behind `adj_mut_raw` (`#[cfg(test)]`).
    #[must_use]
    pub(crate) fn adj_entries(&self) -> &HashMap<Ix, Adj<Ix>> {
        &self.adj
    }

    /// Parent ids (incoming links) of `id`, in insertion order. Read-only;
    /// returns an empty slice for an unknown id (never panics). See
    /// [`Graph::children`].
    #[must_use]
    pub fn parents(&self, id: Ix) -> &[Ix] {
        self.adj.get(&id).map_or(&[], |a| a.parents.as_slice())
    }

    /// Crate-internal raw mutable access to the adjacency entry of `id`
    /// (**low-level, test/fixture use only** — same role as the `get_mut`
    /// bypass had for adjacency before chantier A2): bypasses link
    /// validation, so it can build an incoherent graph. Returns `None` for
    /// an unknown id.
    ///
    /// **The incremental closure is invalidated conservatively before
    /// returning the reference** (same rule as [`Graph::get_mut`], P0 MR 2):
    /// queries fall back to on-the-fly reachability until an explicit
    /// [`Graph::try_rebuild_closure`]. Only compiled in test builds — the
    /// non-test raw path is [`Graph::apply_link_raw`].
    #[cfg(test)]
    pub(crate) fn adj_mut_raw(&mut self, id: Ix) -> Option<&mut Adj<Ix>> {
        self.closure_valid = false;
        self.adj.get_mut(&id)
    }

    /// Whether `origin -> child` link exists.
    #[must_use]
    pub fn has_child(&self, origin: Ix, dest: Ix) -> bool {
        self.children(origin).contains(&dest)
    }

    /// All node ids, sorted by id ascending.
    #[must_use]
    pub fn all_ids(&self) -> Vec<Ix> {
        let mut ids: Vec<Ix> = self.nodes.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// Root node ids (no parents), sorted by id ascending.
    #[must_use]
    pub fn root_ids(&self) -> Vec<Ix> {
        let mut roots: Vec<Ix> = self
            .nodes
            .keys()
            .filter(|&id| self.parents(*id).is_empty())
            .copied()
            .collect();
        roots.sort_unstable();
        roots
    }

    /// Flat list of descendants (excluding the node itself), deduplicated and
    /// sorted by id.
    #[must_use]
    pub fn descendant_ids(&self, id: Ix) -> Vec<Ix> {
        // MR-6a (note 119 G2): inline BFS mutualized into the shared helper
        // (src/traversal.rs); sorted output unchanged. Chantier A2: the
        // helper reads `Graph::adj`.
        let mut out: Vec<Ix> = self.bfs_reachable_set(id, Dir::Out).into_iter().collect();
        out.sort_unstable();
        out
    }

    /// Flat list of ancestors (excluding the node itself), deduplicated and
    /// sorted by id.
    #[must_use]
    pub fn ancestor_ids(&self, id: Ix) -> Vec<Ix> {
        // MR-6a (note 119 G2): inline BFS mutualized into the shared helper
        // (src/traversal.rs); sorted output unchanged. Chantier A2: the
        // helper reads `Graph::adj`.
        let mut out: Vec<Ix> = self.bfs_reachable_set(id, Dir::In).into_iter().collect();
        out.sort_unstable();
        out
    }

    /// Leaf descendants (excluding the node itself), sorted by id.
    #[must_use]
    pub fn leaf_ids(&self, id: Ix) -> Vec<Ix> {
        self.descendant_ids(id)
            .into_iter()
            // same contract as before chantier A2: a dangling descendant id
            // (incoherent graph) is NOT a leaf
            .filter(|&d| self.nodes.contains_key(&d) && self.children(d).is_empty())
            .collect()
    }

    /// Whether `b` is reachable from `a` by following child links (early-exit BFS).
    ///
    /// MR-6a (note 119 G2): deliberately NOT mutualized into
    /// `bfs_reachable_set` — the early exit avoids allocating a full
    /// reachable set on this hot validation path (`reaches` → link checks).
    fn reachable(&self, a: Ix, b: Ix) -> bool {
        if a == b {
            return true;
        }
        let mut seen = HashSet::from([a]);
        let mut queue = VecDeque::from([a]);
        while let Some(cur) = queue.pop_front() {
            for &c in self.children(cur) {
                if c == b {
                    return true;
                }
                if seen.insert(c) {
                    queue.push_back(c);
                }
            }
        }
        false
    }

    /// Whether `a` is a strict ancestor of `b` (a != b and b is a descendant of a).
    ///
    /// In a multitree the descendants of any node induce a tree, so there is a
    /// unique directed path between any two comparable nodes (no diamond, Kirsh
    /// CHI'94). Dually, the ancestors of any node induce a tree **when the
    /// component has a single root**; with several roots (allowed — a forest
    /// is a multitree) they induce a forest, and two nodes may then have
    /// several incomparable lowest common ancestors — see
    /// [`Graph::lowest_common_ancestors`].
    /// Ref: Kirsh, CHI'94 ("Celebrating Interdependence"); ancestry labeling
    /// schemes: Fraigniaud, arXiv:0909.2733 / arXiv:1407.5011.
    #[must_use]
    pub fn is_ancestor(&self, a: Ix, b: Ix) -> bool {
        a != b && self.reachable(a, b)
    }

    /// Whether `nodes` forms an **antichain**: no two distinct nodes of the
    /// subset are comparable (neither is an ancestor of the other).
    ///
    /// Duplicate ids in the input are ignored. Returns `false` if any id is
    /// not present in the graph (the subset cannot be verified). Empty and
    /// singleton subsets are antichains. O(k²) reachability queries for a
    /// subset of size k. Best-effort on incoherent graphs, no panic.
    ///
    /// Ref: Dilworth's theorem (poset width); networkx `is_antichain`.
    #[must_use]
    pub fn is_antichain(&self, nodes: &[Ix]) -> bool {
        let mut ids: Vec<Ix> = nodes.to_vec();
        ids.sort_unstable();
        ids.dedup();
        if ids.iter().any(|id| !self.nodes.contains_key(id)) {
            return false;
        }
        for (i, &a) in ids.iter().enumerate() {
            for &b in &ids[i + 1..] {
                if self.is_ancestor(a, b) || self.is_ancestor(b, a) {
                    return false;
                }
            }
        }
        true
    }

    /// Core of Dilworth's theorem on the poset induced by reachability:
    /// maximum bipartite matching on the comparability graph (strict
    /// transitive closure), plus König's alternating-reachability sets
    /// used to reconstruct both the maximum antichain and the minimum
    /// chain partition.
    ///
    /// Returns `(ids, match_l, match_r, in_l, in_r)`: `ids` are the node
    /// ids sorted ascending; `match_l[i]` / `match_r[j]` are the matching
    /// partners (positions in `ids`, `None` if unmatched); `in_l` / `in_r`
    /// mark the vertices reachable from unmatched left vertices by
    /// alternating paths (non-matching edges L→R, matching edges R→L).
    ///
    /// Deterministic: vertices and neighbours are processed in ascending
    /// id order, so the matching (and hence the outputs of
    /// [`Graph::max_antichain`] / [`Graph::min_chain_cover`]) is stable
    /// across runs.
    ///
    /// On an incoherent graph (dangling adjacency, e.g. via the
    /// [`Graph::get_mut`] bypass or unvalidated deserialization —
    /// `descendant_ids` includes dangling ids), those dangling ids are
    /// **ignored** rather than causing a panic: the result is the same as
    /// on the coherent subgraph.
    #[allow(clippy::type_complexity)]
    fn dilworth_matching(
        &self,
    ) -> (
        Vec<Ix>,
        Vec<Option<usize>>,
        Vec<Option<usize>>,
        Vec<bool>,
        Vec<bool>,
    ) {
        let mut ids = self.all_ids();
        ids.sort_unstable();
        let n = ids.len();
        let pos: HashMap<Ix, usize> = ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();

        // Comparability relation: comp[i] = positions of the strict
        // descendants of ids[i], ascending (deterministic neighbour order).
        // Dangling descendant ids (incoherent graph) are skipped, as for
        // dangling parents everywhere else: `descendant_ids` includes them,
        // `pos` does not — index with `get`, never `pos[&d]`.
        let mut comp: Vec<Vec<usize>> = Vec::with_capacity(n);
        for &id in &ids {
            let mut d: Vec<usize> = self
                .descendant_ids(id)
                .iter()
                .filter_map(|&d| pos.get(&d).copied())
                .collect();
            d.sort_unstable();
            comp.push(d);
        }

        // Maximum bipartite matching (Kuhn's augmenting paths).
        let mut match_l: Vec<Option<usize>> = vec![None; n];
        let mut match_r: Vec<Option<usize>> = vec![None; n];
        for i in 0..n {
            let mut seen = vec![false; n];
            kuhn_augment(i, &comp, &mut match_l, &mut match_r, &mut seen);
        }

        // König's alternating reachability from unmatched left vertices.
        let mut in_l = vec![false; n];
        let mut in_r = vec![false; n];
        let mut stack: Vec<(bool, usize)> = Vec::new(); // (is_left, position)
        for (i, m) in match_l.iter().enumerate() {
            if m.is_none() {
                in_l[i] = true;
                stack.push((true, i));
            }
        }
        while let Some((is_left, v)) = stack.pop() {
            if is_left {
                for &j in &comp[v] {
                    if match_l[v] != Some(j) && !in_r[j] {
                        in_r[j] = true;
                        stack.push((false, j));
                    }
                }
            } else if let Some(i) = match_r[v]
                && !in_l[i]
            {
                in_l[i] = true;
                stack.push((true, i));
            }
        }
        (ids, match_l, match_r, in_l, in_r)
    }

    /// A **maximum antichain** of the poset induced by the graph's
    /// reachability: the largest set of nodes pairwise incomparable (no
    /// directed path between any two of them).
    ///
    /// Computed via **Dilworth's theorem**: the maximum antichain size
    /// equals `n − m` where `m` is the maximum bipartite matching on the
    /// comparability graph (strict transitive closure); the antichain
    /// itself is reconstructed from König's minimum-cut alternating
    /// reachability. Returns the node ids sorted ascending (deterministic
    /// across runs).
    ///
    /// Dangling adjacency references (incoherent graph — [`Graph::get_mut`]
    /// bypass or unvalidated deserialization) are ignored, never a panic:
    /// the result equals the one on the coherent subgraph.
    ///
    /// Complexity: `O(n·(n+e))` for the transitive closure (one BFS per
    /// node) plus `O(n·m_c)` for the matching, where `m_c` is the number
    /// of comparable pairs — fine for small to medium graphs; the
    /// comparability relation is inherently dense on chain-like graphs.
    ///
    /// Ref: Dilworth (1950), *A decomposition theorem for partially ordered
    /// sets*, Annals of Mathematics 51(1), 161–166; König (1916) for the
    /// bipartite min-cut reconstruction.
    #[must_use]
    pub fn max_antichain(&self) -> Vec<Ix> {
        let (ids, _, _, in_l, in_r) = self.dilworth_matching();
        ids.iter()
            .enumerate()
            .filter(|(i, _)| in_l[*i] && !in_r[*i])
            .map(|(_, &id)| id)
            .collect()
    }

    /// A **minimum chain partition** of the poset induced by the graph's
    /// reachability: a partition of all nodes into the fewest possible
    /// chains (totally ordered subsets), the dual of
    /// [`Graph::max_antichain`] by Dilworth's theorem — both counts are
    /// equal (`n − m`, `m` = maximum bipartite matching on the
    /// comparability graph).
    ///
    /// Each returned chain is a list of node ids ordered by reachability
    /// (each node is a strict ancestor of the next); chains are ordered
    /// by their first element (deterministic across runs).
    ///
    /// Dangling adjacency references (incoherent graph — [`Graph::get_mut`]
    /// bypass or unvalidated deserialization) are ignored, never a panic:
    /// the result equals the one on the coherent subgraph.
    ///
    /// Complexity: same as [`Graph::max_antichain`] (shared computation).
    #[must_use]
    pub fn min_chain_cover(&self) -> Vec<Vec<Ix>> {
        let (ids, match_l, match_r, _, _) = self.dilworth_matching();
        let n = ids.len();
        // Matched edges (i → j) mean "j follows i in a chain": every node
        // has at most one successor (match_l) and one predecessor
        // (match_r), so the matched edges form disjoint chains. Chains
        // start at nodes with no predecessor; reachability order is
        // strictly increasing, so no cycle is possible on a valid DAG.
        let mut visited = vec![false; n];
        let mut chains: Vec<Vec<Ix>> = Vec::new();
        for (start, pred) in match_r.iter().enumerate() {
            if pred.is_some() {
                continue; // has a predecessor: not a chain start
            }
            let mut chain = Vec::new();
            let mut cur = start;
            loop {
                if visited[cur] {
                    break; // safety net; unreachable on a valid DAG
                }
                visited[cur] = true;
                chain.push(ids[cur]);
                match match_l[cur] {
                    Some(next) => cur = next,
                    None => break,
                }
            }
            chains.push(chain);
        }
        chains
    }

    /// Classifies the graph's structure against the constraint sets: which
    /// of [`Multitree`] / [`crate::constraints::Dag`] the structure satisfies, or whether it
    /// contains a directed cycle (outside mirt's perimeter).
    ///
    /// Returns a [`ConstraintClass`] with a **witness** when the strict
    /// multitree invariants do not hold: the diamond pair `(a, b)` with two
    /// distinct paths `a -> b`, or one detected cycle in link order. The
    /// classification is deterministic (ascending id order).
    ///
    /// On a graph built through the validated API the result always matches
    /// the graph's own constraint parameter `C`; the method is meant for
    /// **imported / deserialized / otherwise unvalidated** data, to choose
    /// the right `Graph<C>` type — see also the auto-dispatched readers
    /// (`auto_from_node_link_json`, `auto_from_graphml`, feature-gated in
    /// the `io` module).
    ///
    /// Complexity: `O(n + e)` for the cycle check, plus the diamond check
    /// (ancestor sets in topological order + pairwise parent intersections,
    /// `O(Σ k_x² · |anc|)` over multi-parent nodes `x`).
    #[must_use]
    pub fn classify_constraints(&self) -> ConstraintClass<Ix> {
        // Links are read from the graph adjacency (`adj`, chantier A2) —
        // consistent with to_graphml / has_child, and meaningful on incoherent
        // graphs (e.g. hand-mutated fixtures) where the weights table may
        // diverge from the adjacency.
        let nodes: Vec<Ix> = self.nodes().keys().copied().collect();
        let mut links: Vec<(Ix, Ix)> = Vec::new();
        for &id in self.nodes().keys() {
            for &c in self.children(id) {
                links.push((id, c));
            }
        }
        classify_structure(&nodes, &links)
    }

    /// All directed paths from `a` to `b` (each path is a list of node ids
    /// starting at `a` and ending at `b`). DFS enumeration, O(V + E).
    ///
    /// In a valid multitree there is at most one such path (uniqueness of the
    /// path between comparable nodes, Kirsh CHI'94), so the result has length
    /// 0 or 1; this function doubles as a path-query validation tool.
    /// Ref: arXiv:2208.04216 (learning multitrees with path queries).
    ///
    /// **Caveat**: on a general DAG (`Graph<Dag>` or an unvalidated import)
    /// the number of paths can be **exponential** in the graph size (stacked
    /// diamonds) — prefer [`Graph::is_ancestor`] when only existence matters.
    #[must_use]
    pub fn paths_between(&self, a: Ix, b: Ix) -> Vec<Vec<Ix>> {
        let mut paths = Vec::new();
        let mut path = vec![a];
        let mut on_path = HashSet::from([a]);
        self.dfs_paths(a, b, &mut path, &mut on_path, &mut paths);
        paths
    }

    /// Number of distinct directed paths from `from` to `to`, counted by
    /// dynamic programming over a topological order: `c[v] = Σ c[u]` over
    /// the parents `u` of `v`, with `c[from] = 1`. Complexity: O((V + E) log V)
    /// including the heap-based Kahn topological sort
    /// ([`Graph::topological_order`]); the DP itself is O(V + E).
    ///
    /// Conventions: `count_paths(a, a) = 1` (the length-0 path, consistent
    /// with [`Graph::paths_between`]); unknown endpoints score 0. Counts
    /// **saturate** at `u64::MAX` rather than panicking (stacked diamonds
    /// can produce astronomically many paths). On incoherent graphs with
    /// cycles the count is ill-defined but terminates (best-effort, no
    /// panic) — prefer this over [`Graph::paths_between`] whenever only the
    /// count matters, since enumeration can be exponential.
    #[must_use]
    pub fn count_paths(&self, from: Ix, to: Ix) -> u64 {
        if !self.nodes.contains_key(&from) || !self.nodes.contains_key(&to) {
            return 0;
        }
        let mut c: HashMap<Ix, u64> = HashMap::new();
        c.insert(from, 1);
        for v in self.topological_order() {
            if v == from {
                continue; // paths start here; do not accumulate into `from`
            }
            let mut total: u64 = 0;
            for &p in self.parents(v) {
                total = total.saturating_add(c.get(&p).copied().unwrap_or(0));
            }
            if total > 0 {
                c.insert(v, total);
            }
        }
        c.get(&to).copied().unwrap_or(0)
    }

    fn dfs_paths(
        &self,
        cur: Ix,
        b: Ix,
        path: &mut Vec<Ix>,
        on_path: &mut HashSet<Ix>,
        paths: &mut Vec<Vec<Ix>>,
    ) {
        if cur == b {
            paths.push(path.clone());
            return;
        }
        for &c in self.children(cur) {
            if on_path.contains(&c) {
                continue; // cycle guard (multitrees are acyclic)
            }
            on_path.insert(c);
            path.push(c);
            self.dfs_paths(c, b, path, on_path, paths);
            path.pop();
            on_path.remove(&c);
        }
    }

    /// Lowest common ancestor of `a` and `b`: the common ancestor closest to
    /// them.
    ///
    /// **Uniqueness requires the common ancestors to be comparable** — e.g. a
    /// single root per connected component: the descendants of any node then
    /// induce a tree (duality, Kirsh CHI'94) and the LCA is unique. With
    /// **several roots** (allowed in a multitree/forest, see
    /// [`crate::constraints::Multitree`]), two nodes can have several
    /// *incomparable* lowest common ancestors even though every pair of
    /// comparable nodes still has a unique path: in `1→3, 1→4, 2→3, 2→4` (a
    /// valid multitree — 1 and 2 have no common ancestor, hence no diamond),
    /// both 1 and 2 are lowest common ancestors of 3 and 4. In that case this
    /// method returns the **smallest-id** LCA (deterministic); use
    /// [`Graph::lowest_common_ancestors`] for the full set.
    ///
    /// Ref: Aho, Hopcroft & Ullman 1973 (LCA problem); Kirsh CHI'94.
    #[must_use]
    pub fn lowest_common_ancestor(&self, a: Ix, b: Ix) -> Option<Ix>
    where
        C: UniquePath,
    {
        if a == b {
            return self.get(a).map(|_| a);
        }
        if self.is_ancestor(a, b) {
            return Some(a);
        }
        if self.is_ancestor(b, a) {
            return Some(b);
        }
        // Delegate to the plural API and take its first element (the LCAs are
        // sorted by id, so this is the smallest-id LCA, as documented).
        //
        // A level-order BFS cannot implement this contract in a forest: the
        // lowest common ancestors of incomparable nodes can sit at **different**
        // BFS depths (e.g. `1→2→4, 3→4, 1→5, 3→5` — the LCAs of (5, 4) are
        // {1, 3}, at depths 2 and 1 from 4), so the first level hit is not
        // necessarily the one holding the smallest-id LCA (regression test:
        // `tests/lca_multi_root.rs`, `singular_lca_smallest_id_across_bfs_depths`).
        // The fast paths above keep the comparable case (unique LCA) cheap;
        // the incomparable case pays the plural API's cost for correctness.
        self.lowest_common_ancestors(a, b).first().copied()
    }

    /// All **lowest** common ancestors of `a` and `b`, sorted by id: the common
    /// ancestors that have no proper descendant which is also a common
    /// ancestor. Available for any constraint set `C`.
    ///
    /// In a strict multitree (`C: UniquePath`) with a **single root per
    /// component** the result has exactly one element and matches
    /// [`Graph::lowest_common_ancestor`]. With **several roots** (forests) or in a
    /// general DAG (criss-cross merges, multiple merge bases), several
    /// incomparable LCAs can exist even though every pair of comparable nodes has
    /// a unique path — this is exactly the strict/general realizability
    /// dichotomy of arXiv:2511.07965 (Lindeberg et al., extending Aho et al.
    /// from trees to DAGs). [`Graph::lowest_common_ancestor`] then returns the
    /// smallest-id element of this vector.
    #[must_use]
    pub fn lowest_common_ancestors(&self, a: Ix, b: Ix) -> Vec<Ix> {
        if a == b {
            return self.get(a).map(|_| vec![a]).unwrap_or_default();
        }
        if self.is_ancestor(a, b) {
            return vec![a];
        }
        if self.is_ancestor(b, a) {
            return vec![b];
        }
        let common = self.common_ancestors(a, b);
        let set: HashSet<Ix> = common.iter().copied().collect();
        let mut out: Vec<Ix> = common
            .into_iter()
            .filter(|&c| !set.iter().any(|&d| d != c && self.is_ancestor(c, d)))
            .collect();
        out.sort_unstable();
        out
    }

    /// Common ancestors of `a` and `b`, sorted by id.
    #[must_use]
    pub fn common_ancestors(&self, a: Ix, b: Ix) -> Vec<Ix> {
        let aa: HashSet<Ix> = self.ancestor_ids(a).into_iter().collect();
        let mut out: Vec<Ix> = self
            .ancestor_ids(b)
            .into_iter()
            .filter(|x| aa.contains(x))
            .collect();
        out.sort_unstable();
        out
    }

    /// Depth of `id`: length of the longest directed path from any root to `id`
    /// (0 for a root). Computed over a topological order (Kahn), O(V + E).
    #[must_use]
    pub fn depth(&self, id: Ix) -> usize {
        if self.get(id).is_none() {
            return 0;
        }
        // MR-6b (note 119 G1): the Kahn longest-path loop is mutualized into
        // `depth_map` (src/traversal.rs), shared with
        // `topological_generations`; lookup unchanged.
        self.depth_map().get(&id).copied().unwrap_or(0)
    }

    /// Height of `id`: length of the longest directed path from `id` down to a
    /// leaf (0 for a leaf). Iterative post-order DFS with memoization,
    /// O(V + E).
    ///
    /// Cycle-safe: on an incoherent graph (e.g. deserialized without
    /// validation) a back edge is skipped instead of being followed, so the
    /// traversal terminates instead of overflowing the stack; the returned
    /// value is then simply not meaningful. Dangling child ids count as
    /// leaves (height 0), as before.
    #[must_use]
    pub fn height(&self, id: Ix) -> usize {
        let mut memo: HashMap<Ix, usize> = HashMap::new();
        // (node, next child index) stack; `on_stack` marks the gray nodes so
        // a back edge can be skipped instead of followed (cycle guard).
        let mut on_stack: HashSet<Ix> = HashSet::from([id]);
        let mut stack: Vec<(Ix, usize)> = vec![(id, 0)];
        while let Some((cur, idx)) = stack.pop() {
            if memo.contains_key(&cur) {
                on_stack.remove(&cur);
                continue;
            }
            let children: Vec<Ix> = self.children(cur).to_vec();
            if idx < children.len() {
                stack.push((cur, idx + 1));
                let c = children[idx];
                if memo.contains_key(&c) || on_stack.contains(&c) {
                    continue; // already computed, or back edge (cycle): skip
                }
                on_stack.insert(c);
                stack.push((c, 0));
            } else {
                let h = if children.is_empty() {
                    0
                } else {
                    1 + children
                        .iter()
                        .map(|c| memo.get(c).copied().unwrap_or(0))
                        .max()
                        .unwrap_or(0)
                };
                memo.insert(cur, h);
                on_stack.remove(&cur);
            }
        }
        memo.get(&id).copied().unwrap_or(0)
    }

    /// Number of nodes in the subtree rooted at `id` (including `id`).
    #[must_use]
    pub fn subtree_size(&self, id: Ix) -> usize {
        self.descendant_ids(id).len() + 1
    }

    /// Induced sub-multitree of the descendants of `root` (including `root`):
    /// nodes and links restricted to that set. Any subset of a multitree is
    /// itself a multitree, so the result is always valid.
    /// Ref: Wikipedia, "Multitree" (reachable subgraph induces a tree).
    #[must_use]
    pub fn induced_subtree(&self, root: Ix) -> Graph<C, N, E, Ix>
    where
        N: Clone,
        E: Clone + Default,
    {
        let mut sub: HashSet<Ix> = HashSet::from([root]);
        sub.extend(self.descendant_ids(root));
        self.filter(|n| sub.contains(&n.id()))
    }

    // MR-6c (note 119 G3): mutualized helpers shared by the four
    // sub-graph rebuild functions (`filter`, `try_filter`,
    // `transitive_reduction`, `try_transitive_reduction`). Only the loops
    // that were byte-for-byte identical are mutualized here; the re-link
    // loops stay inline at each call site (a comment there says why):
    // they differ in iteration order (HashMap vs sorted, for a
    // deterministic first-error witness) and in error/weight policy
    // (ignore + `E::default()` fallback vs fail-closed `MissingWeight`).
    //
    // Private to this module: all four callers live in `model.rs` (unlike
    // the MR-6a/6b traversal helpers, which are shared with `centrality`).

    /// Copies the nodes satisfying `pred` into `out`, with links cleared.
    ///
    /// Byte-for-byte the node-copy loop `filter`/`try_filter` historically
    /// ran inline; the transitive-reduction pair uses
    /// [`Graph::copy_all_nodes_into`] (predicate constantly true).
    fn copy_nodes_into(&self, out: &mut Self, pred: impl Fn(&N) -> bool)
    where
        N: Clone,
    {
        for n in self.nodes.values() {
            if pred(n) {
                // chantier A2: the payload carries no adjacency, and
                // `add_node` creates a fresh empty `adj` entry — the old
                // `clear_links()` call is vacuous now.
                out.add_node(n.clone());
            }
        }
    }

    /// Copies ALL nodes into `out`, with links cleared (predicate
    /// constantly true) — the historical inline loop of the
    /// transitive-reduction pair.
    fn copy_all_nodes_into(&self, out: &mut Self)
    where
        N: Clone,
    {
        self.copy_nodes_into(out, |_| true);
    }

    /// Redundancy check of the transitive-reduction pair: edge
    /// `origin -> child` is redundant iff another child `w` of `origin`
    /// reaches `child` (early-exit BFS reachability, polynomial on any
    /// input — see the `transitive_reduction` rustdoc).
    ///
    /// Byte-for-byte the check both variants historically ran inline. A
    /// missing origin cannot make an edge redundant (callers iterate over
    /// existing nodes); returning false keeps the edge so the fail-closed
    /// variant reports the incoherence instead of panicking here.
    fn edge_is_redundant(&self, origin: Ix, child: Ix) -> bool {
        if !self.nodes.contains_key(&origin) {
            return false;
        };
        self.children(origin)
            .iter()
            .any(|&w| w != child && self.reachable(w, child))
    }

    // MR-6c élargi (note 119 G3): helpers shared by the set-operation
    // rebuilds `union`, `intersection` and `difference`. As in MR-6c
    // strict, only byte-for-byte identical loop bodies are mutualized;
    // the edge-SELECTION loops stay inline at each call site (they encode
    // the set semantics), and `union`'s node-copy loop stays inline (it
    // iterates `other` into a `self.clone()` base — a different shape).

    /// Copies the nodes with the given ids from `self` into `g`: payloads
    /// cloned, links cleared, id re-set from the map key (normalizes an
    /// incoherent key/id mismatch to the key), in the given order.
    ///
    /// Byte-for-byte the node-copy loop shared by `intersection` and
    /// `difference` (ascending id order, `get` + skip on missing id).
    fn copy_ids_into(&self, g: &mut Self, ids: &[Ix])
    where
        N: Clone,
    {
        for &id in ids {
            let Some(n) = self.get(id) else {
                continue; // unreachable: id comes from self's own keys
            };
            let mut n2 = n.clone();
            // chantier A2: no adjacency in the payload to clear — `add_node`
            // inserts a fresh empty `adj` entry, rebuilt by link_weighted below
            n2.set_id(id);
            g.add_node(n2);
        }
    }

    /// Re-applies an edge list onto `g`, fail-closed: the list is sorted
    /// first (deterministic first-error witness), every edge must carry a
    /// weight entry in `weights_source` ([`LinkError::MissingWeight`]
    /// otherwise — never silently dropped or defaulted), then edges are
    /// re-applied through [`Graph::link_weighted`] in ascending order.
    ///
    /// Byte-for-byte the re-application tail shared by `intersection` and
    /// `difference` (weights from `self`); `union` reuses the same helper
    /// with `weights_source = other` and maps the error into
    /// [`UnionError::InvalidLink`] at its call site.
    fn reapply_edges_fail_closed(
        g: &mut Self,
        weights_source: &Self,
        mut edge_list: Vec<(Ix, Ix)>,
    ) -> Result<(), LinkError<Ix>>
    where
        N: Clone,
        E: Clone,
    {
        edge_list.sort_unstable();
        let mut links: Vec<(Ix, Ix, E)> = Vec::with_capacity(edge_list.len());
        for (a, b) in edge_list {
            let Some(w) = weights_source.weights().get(&(a, b)) else {
                return Err(LinkError::MissingWeight {
                    origin: a,
                    destination: b,
                });
            };
            links.push((a, b, w.clone()));
        }
        for (a, b, w) in links {
            g.link_weighted(a, b, w)?;
        }
        Ok(())
    }

    /// Sub-multitree induced by a node predicate: keeps the nodes for which
    /// `pred` holds and the links whose both endpoints are kept (edge weights
    /// are preserved).
    ///
    /// Known limit (P1 debt, plan note 106 MR 1 bounded sweep): this
    /// infallible signature cannot refuse incoherent input. A kept link
    /// without a weight entry receives `E::default()` and a rejected
    /// re-application is ignored, where fail-closed would require a
    /// `Result`. Use [`Graph::validate_global`] on the source graph first
    /// when the input may be incoherent; the fail-closed variant is
    /// [`Graph::try_filter`] (P1 MR 3).
    /// Ref: Furnas & Zacks, CHI'94 (reusing hierarchical structure).
    #[must_use]
    pub fn filter(&self, pred: impl Fn(&N) -> bool) -> Graph<C, N, E, Ix>
    where
        N: Clone,
        E: Clone + Default,
    {
        let mut out = Graph::new();
        // MR-6c (note 119 G3): node-copy loop mutualized into
        // `copy_nodes_into` (byte-for-byte identical in the four rebuild
        // functions). The re-link loop below stays inline on purpose:
        // unsorted HashMap order, `let _ =` error ignoring and the
        // `E::default()` fallback on a missing weight entry are the
        // infallible contract — `try_filter` re-links in sorted order and
        // fails closed with `MissingWeight`.
        self.copy_nodes_into(&mut out, pred);
        for &id in self.nodes.keys() {
            if !out.nodes.contains_key(&id) {
                continue;
            }
            for &c in self.children(id) {
                if out.nodes.contains_key(&c) {
                    if let Some(w) = self.weights.get(&(id, c)) {
                        let _ = out.link_weighted(id, c, w.clone());
                    } else {
                        let _ = out.link(id, c);
                    }
                }
            }
        }
        out
    }

    /// Fail-closed variant of [`Graph::filter`] (P1 MR 3, plan note 111
    /// item F): same node/link selection, but incoherent input is **refused**
    /// instead of silently defaulted — a kept link without a weight entry
    /// returns [`LinkError::MissingWeight`] and a rejected re-application
    /// propagates its [`LinkError`] (e.g. `Cycle` on an incoherent source),
    /// where [`Graph::filter`] would invent `E::default()` or ignore the
    /// error. Nodes and children are re-applied in sorted order so the
    /// first error witness is deterministic.
    ///
    /// Boundary: this does not replace [`Graph::validate_global`] —
    /// structural checks (dangling references, asymmetry) remain its job;
    /// no new `C: GlobalConstraints` bound is introduced.
    pub fn try_filter(&self, pred: impl Fn(&N) -> bool) -> Result<Graph<C, N, E, Ix>, LinkError<Ix>>
    where
        N: Clone,
        E: Clone + Default,
    {
        let mut out = Graph::new();
        // MR-6c (note 119 G3): node-copy loop mutualized into
        // `copy_nodes_into` (see `filter`). The re-link loop below stays
        // inline on purpose: sorted ids/children give a deterministic
        // first-error witness and `?` / `MissingWeight` are the fail-closed
        // contract — `filter` ignores errors and defaults missing weights.
        self.copy_nodes_into(&mut out, pred);
        let mut ids: Vec<Ix> = self.nodes.keys().copied().collect();
        ids.sort_unstable();
        for id in ids {
            if !out.nodes.contains_key(&id) {
                continue;
            }
            let mut children: Vec<Ix> = self.children(id).to_vec();
            children.sort_unstable();
            for c in children {
                if !out.nodes.contains_key(&c) {
                    continue;
                }
                match self.weights.get(&(id, c)) {
                    Some(w) => out.link_weighted(id, c, w.clone())?,
                    None => {
                        return Err(LinkError::MissingWeight {
                            origin: id,
                            destination: c,
                        });
                    }
                }
            }
        }
        Ok(out)
    }

    /// Difference between the subtrees rooted at `a` and `b` (by node/edge sets).
    /// Ref: arXiv:2208.04216 (comparing/reconstructing multitrees).
    #[must_use]
    pub fn diff_subtrees(&self, a: Ix, b: Ix) -> SubtreeDiff<Ix>
    where
        N: Clone,
        E: Clone + Default,
    {
        let sa = self.induced_subtree(a);
        let sb = self.induced_subtree(b);
        let na: HashSet<Ix> = sa.nodes.keys().copied().collect();
        let nb: HashSet<Ix> = sb.nodes.keys().copied().collect();
        let ea: HashSet<(Ix, Ix)> = sa
            .nodes
            .keys()
            .flat_map(|&id| {
                sa.children(id)
                    .iter()
                    .map(move |&c| (id, c))
                    .collect::<Vec<_>>()
            })
            .collect();
        let eb: HashSet<(Ix, Ix)> = sb
            .nodes
            .keys()
            .flat_map(|&id| {
                sb.children(id)
                    .iter()
                    .map(move |&c| (id, c))
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut only_a: Vec<Ix> = na.difference(&nb).copied().collect();
        let mut only_b: Vec<Ix> = nb.difference(&na).copied().collect();
        only_a.sort_unstable();
        only_b.sort_unstable();
        let mut edges_only_a: Vec<(Ix, Ix)> = ea.difference(&eb).copied().collect();
        let mut edges_only_b: Vec<(Ix, Ix)> = eb.difference(&ea).copied().collect();
        edges_only_a.sort_unstable();
        edges_only_b.sort_unstable();
        SubtreeDiff {
            only_a,
            only_b,
            edges_only_a,
            edges_only_b,
        }
    }

    /// Topological order of all nodes (Kahn's algorithm), parents before
    /// children, ties broken by ascending id. O((V + E) log V).
    ///
    /// On an incoherent graph (e.g. deserialized without validation, with a
    /// cycle), Kahn's algorithm cannot emit the nodes inside the cycle:
    /// they are appended at the end in ascending id order, so the result
    /// always contains every node exactly once and the traversal terminates.
    #[must_use]
    pub fn topological_order(&self) -> Vec<Ix> {
        // P6 (lot 20, constat 2): the Kahn + min-heap skeleton is mutualized
        // into `kahn_order` (src/traversal.rs), shared with
        // `lexicographical_topological_sort`. Here the heap key is the id
        // itself: smallest id first, without re-sorting the frontier at
        // every step; cycle nodes are appended in ascending id order.
        self.kahn_order(|id, _| id)
    }

    /// All topological orders of the graph, enumerated by backtracking over
    /// Kahn's algorithm (at each step, any in-degree-0 node may come next).
    ///
    /// **The number of topological sorts can be exponential** (an
    /// antichain of k nodes has k! orders) — `limit` is a mandatory guard:
    /// the function returns at most `limit` sorts and fails with
    /// [`TopologicalSortsError::LimitExceeded`] as soon as a
    /// (limit + 1)-th sort would be produced. `limit = 0` therefore always
    /// fails on any graph (even empty, which has exactly one — empty —
    /// sort). Enumeration order is deterministic (ascending node id at each
    /// choice).
    ///
    /// On incoherent graphs with cycles, branches that dead-end (no
    /// available node before completion) are abandoned; the result may be
    /// incomplete but the traversal always terminates (best-effort, no
    /// panic). Recursion depth equals the node count, like
    /// [`Graph::paths_between`].
    pub fn all_topological_sorts(
        &self,
        limit: usize,
    ) -> Result<Vec<Vec<Ix>>, TopologicalSortsError> {
        // in-degree over existing parents only (dangling parents ignored —
        // best effort on incoherent graphs). MR-6b (note 119 G1): kept
        // inline — this variant deliberately differs from `indeg_map`
        // (which counts all parent backlinks).
        let mut indeg: HashMap<Ix, usize> = HashMap::new();
        let mut available: std::collections::BTreeSet<Ix> = std::collections::BTreeSet::new();
        for &v in self.nodes.keys() {
            let d = self
                .parents(v)
                .iter()
                .filter(|&&p| self.nodes.contains_key(&p))
                .count();
            indeg.insert(v, d);
            if d == 0 {
                available.insert(v);
            }
        }
        let mut out = Vec::new();
        let mut current = Vec::new();
        self.enum_sorts(&mut indeg, &mut available, &mut current, &mut out, limit)?;
        Ok(out)
    }

    /// Backtracking enumeration core of [`Graph::all_topological_sorts`].
    fn enum_sorts(
        &self,
        indeg: &mut HashMap<Ix, usize>,
        available: &mut std::collections::BTreeSet<Ix>,
        current: &mut Vec<Ix>,
        out: &mut Vec<Vec<Ix>>,
        limit: usize,
    ) -> Result<(), TopologicalSortsError> {
        if current.len() == self.nodes.len() {
            if out.len() >= limit {
                return Err(TopologicalSortsError::LimitExceeded { limit });
            }
            out.push(current.clone());
            return Ok(());
        }
        // BTreeSet iterates in ascending id order — deterministic enumeration
        let candidates: Vec<Ix> = available.iter().copied().collect();
        for v in candidates {
            available.remove(&v);
            current.push(v);
            let mut decremented: Vec<Ix> = Vec::new();
            let mut newly: Vec<Ix> = Vec::new();
            for &c in self.children(v) {
                if c == v {
                    continue; // self-loop guard (incoherent graphs)
                }
                if let Some(e) = indeg.get_mut(&c)
                    && *e > 0
                {
                    *e -= 1;
                    decremented.push(c);
                    if *e == 0 {
                        available.insert(c);
                        newly.push(c);
                    }
                }
            }
            self.enum_sorts(indeg, available, current, out, limit)?;
            // undo the choice
            for &c in &newly {
                available.remove(&c);
            }
            for &c in &decremented {
                if let Some(e) = indeg.get_mut(&c) {
                    *e += 1;
                }
            }
            current.pop();
            available.insert(v);
        }
        Ok(())
    }

    /// Topological generations (layers): nodes grouped by their depth in the
    /// DAG. Generation 0 contains all roots (nodes with no predecessors),
    /// generation `n` contains nodes whose longest path from any root has
    /// length `n`. Within each generation, nodes are sorted by ascending id.
    ///
    /// Equivalent to networkx `topological_generations` / rustworkx `layers()`.
    /// Useful for layered rendering (TUI, SVG export) and level-based
    /// algorithms. O(V + E).
    #[must_use]
    pub fn topological_generations(&self) -> Vec<Vec<Ix>> {
        // MR-6b (note 119 G1): Kahn longest-path loop mutualized into
        // `depth_map` (src/traversal.rs), shared with `depth`; the grouping
        // below is unchanged.
        let depth: HashMap<Ix, usize> = self.depth_map();
        // Group by depth, sort each generation by ascending id. Only real
        // nodes are grouped: a dangling child id can receive a depth entry
        // above but must not appear in the output.
        let max_depth = depth
            .iter()
            .filter(|(id, _)| self.nodes.contains_key(*id))
            .map(|(_, &d)| d)
            .max()
            .unwrap_or(0);
        let mut generations: Vec<Vec<Ix>> = vec![Vec::new(); max_depth + 1];
        for (&id, &d) in &depth {
            if self.nodes.contains_key(&id) {
                generations[d].push(id);
            }
        }
        // Nodes not reached (incoherent graph with cycles) go to generation 0
        for &id in self.nodes.keys() {
            if !depth.contains_key(&id) {
                generations[0].push(id);
            }
        }
        for generation in &mut generations {
            generation.sort_unstable();
        }
        generations
    }

    /// Lexicographical topological sort: topological order where ties are
    /// broken by a user-provided key extracted from the node payload.
    ///
    /// Equivalent to networkx `lexicographical_topological_sort(G, key)`.
    /// Nodes are emitted parents-before-children; when multiple nodes are
    /// available (indegree 0), the one with the smallest key comes first.
    /// On an incoherent graph (cycle), the nodes Kahn's algorithm cannot emit
    /// are appended at the end sorted by (key, id), so every node appears
    /// exactly once. O((V + E) log V).
    #[must_use]
    pub fn lexicographical_topological_sort<K: Ord>(&self, key: impl Fn(&N) -> K) -> Vec<Ix> {
        // P6 (lot 20, constat 2): same Kahn + min-heap skeleton
        // (`kahn_order`, src/traversal.rs) as `topological_order`; the heap
        // key is the payload key, so the smallest key comes first and a key
        // tie falls back to the heap's id order. Cycle nodes are appended at
        // the end sorted by (key, id), so every node appears exactly once.
        self.kahn_order(|_, n| key(n))
    }

    /// Export the graph in DOT format (Graphviz). Node labels use the
    /// payload's `Debug` representation. Edge weights (if `E: Debug`) are
    /// included as edge labels.
    ///
    /// The output can be rendered with `dot -Tsvg graph.dot -o graph.svg`.
    /// O(V + E).
    ///
    /// **Payload requirement**: the `Debug` implementation must escape double
    /// quotes and backslashes (satisfied by `derive(Debug)` and the default
    /// [`Node`] payload) — labels are embedded in DOT double-quoted strings,
    /// and DOT un-escapes `\"`. A custom payload whose `Debug` does not
    /// escape quotes could break out of the string; this is the caller's
    /// responsibility (code-scanning alert #5 dismissed as false positive
    /// for the default payload).
    #[must_use]
    pub fn to_dot(&self) -> String
    where
        N: fmt::Debug,
        E: fmt::Debug,
    {
        use std::fmt::Write as _;

        // Deterministic output: sort by id (`nodes` is a HashMap). The
        // sorted (id, node) pairs are reused for both passes, avoiding one
        // HashMap lookup per node per pass.
        let mut nodes: Vec<(&Ix, &N)> = self.nodes.iter().collect();
        nodes.sort_unstable_by_key(|entry| entry.0);
        let edge_count: usize = self.nodes.keys().map(|&id| self.children(id).len()).sum();
        let mut out = String::with_capacity(64 + nodes.len() * 48 + edge_count * 40);
        out.push_str("digraph {\n  rankdir=TB;\n  node [shape=box];\n");
        // Nodes
        for (id, node) in nodes.iter() {
            out.push_str("  \"");
            write!(out, "{}", id).ok();
            out.push_str("\" [label=\"");
            write!(out, "{:?}", node).ok();
            out.push_str("\"];\n");
        }
        // Edges
        for (id, _node) in nodes.iter() {
            for &child in self.children(**id) {
                out.push_str("  \"");
                write!(out, "{}", id).ok();
                out.push_str("\" -> \"");
                write!(out, "{}", child).ok();
                out.push('"');
                if let Some(w) = self.weights.get(&(**id, child)) {
                    out.push_str(" [label=\"");
                    write!(out, "{:?}", w).ok();
                    out.push_str("\"]");
                }
                out.push_str(";\n");
            }
        }
        out.push_str("}\n");
        out
    }

    /// Export the graph in GraphML format (XML-based graph exchange standard).
    /// Node labels use the payload's `Debug` representation, XML-escaped.
    ///
    /// GraphML is supported by Gephi, yEd, Cytoscape, and many graph tools.
    /// O(V + E).
    ///
    /// Labels and ids are XML-escaped (`&`, `<`, `>` in content, plus `"` in
    /// attribute values): a payload whose `Debug` output contains XML markup
    /// cannot inject elements into the export (code-scanning alert #4).
    #[must_use]
    pub fn to_graphml(&self) -> String
    where
        N: fmt::Debug,
    {
        use std::fmt::Write as _;

        // Deterministic output: sort by id (`nodes` is a HashMap); the
        // sorted (id, node) pairs are reused for both passes.
        let mut nodes: Vec<(&Ix, &N)> = self.nodes.iter().collect();
        nodes.sort_unstable_by_key(|entry| entry.0);
        let edge_count: usize = self.nodes.keys().map(|&id| self.children(id).len()).sum();
        let mut out = String::with_capacity(128 + nodes.len() * 72 + edge_count * 40);
        out.push_str(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <graphml xmlns=\"http://graphml.graphdrawing.org/xmlns\">\n\
             \x20 <graph id=\"G\" edgedefault=\"directed\">\n",
        );
        for (id, node) in nodes.iter() {
            out.push_str("    <node id=\"");
            write!(XmlAttrEsc(&mut out), "{}", id).ok();
            out.push_str("\">\n      <data key=\"label\">");
            write!(XmlContentEsc(&mut out), "{:?}", node).ok();
            out.push_str("</data>\n    </node>\n");
        }
        for (id, _node) in nodes.iter() {
            for &child in self.children(**id) {
                out.push_str("    <edge source=\"");
                write!(XmlAttrEsc(&mut out), "{}", id).ok();
                out.push_str("\" target=\"");
                write!(XmlAttrEsc(&mut out), "{}", child).ok();
                out.push_str("\"/>\n");
            }
        }
        out.push_str("  </graph>\n</graphml>\n");
        out
    }

    /// Export the graph in node-link JSON format (D3.js / networkx style).
    /// Returns a JSON string with `nodes` and `links` arrays.
    /// Node labels use the payload's `Debug` representation.
    ///
    /// Format: `{"nodes": [{"id": 1, "label": "..."}, ...], "links": [{"source": 1, "target": 2}, ...]}`
    ///
    /// JSON is generated manually to avoid adding a serialization dependency.
    /// String bodies are escaped on the fly (`"`, `\`, and control chars),
    /// so the output is valid JSON even for a custom `Debug` impl that emits
    /// raw control characters. O(V + E).
    #[must_use]
    pub fn to_node_link_json(&self) -> String
    where
        N: fmt::Debug,
    {
        use std::fmt::Write as _;

        // Deterministic output: sort by id (`nodes` is a HashMap); the
        // sorted (id, node) pairs are reused for both passes.
        let mut nodes: Vec<(&Ix, &N)> = self.nodes.iter().collect();
        nodes.sort_unstable_by_key(|entry| entry.0);
        let edge_count: usize = self.nodes.keys().map(|&id| self.children(id).len()).sum();
        let mut out = String::with_capacity(32 + nodes.len() * 56 + edge_count * 28);

        out.push_str("{\"nodes\":[");
        for (i, (id, node)) in nodes.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str("{\"id\":");
            write!(out, "{}", id).ok();
            out.push_str(",\"label\":\"");
            write!(JsonStrEsc(&mut out), "{:?}", node).ok();
            out.push_str("\"}");
        }
        out.push_str("],\"links\":[");
        let mut first = true;
        for (id, _node) in nodes.iter() {
            for &child in self.children(**id) {
                if !first {
                    out.push(',');
                }
                first = false;
                out.push_str("{\"source\":");
                write!(out, "{}", id).ok();
                out.push_str(",\"target\":");
                write!(out, "{}", child).ok();
                out.push('}');
            }
        }
        out.push_str("]}");
        out
    }

    /// Transitive reduction. In a multitree every edge is essential (there is a
    /// unique directed path between comparable nodes, so no edge is transitive),
    /// hence on a valid multitree this is the identity; on a general DAG it
    /// removes redundant edges. Useful as a test invariant:
    /// `assert_eq!(g, g.transitive_reduction())`.
    /// Ref: Kirsh CHI'94 (no diamond ⟺ unique path).
    ///
    /// An edge `id -> c` is redundant iff another child `w` of `id` reaches
    /// `c` — checked with a reachability query (early-exit BFS), **not** by
    /// enumerating paths: `paths_between` materializes all paths, which is
    /// exponential (2^k) on stacked diamonds of a general DAG (code-scanning
    /// alert #6). This keeps the reduction polynomial on any input.
    ///
    /// Known limit (P1 debt, plan note 106 MR 1 bounded sweep): like
    /// [`Graph::filter`], this infallible signature cannot refuse
    /// incoherent input — a kept link without a weight entry receives
    /// `E::default()` and a rejected re-application is ignored. Validate
    /// the source graph first when the input may be incoherent; the
    /// fail-closed variant is [`Graph::try_transitive_reduction`] (P1 MR 3).
    #[must_use]
    pub fn transitive_reduction(&self) -> Graph<C, N, E, Ix>
    where
        N: Clone,
        E: Clone + Default,
    {
        let mut out = Graph::new();
        // MR-6c (note 119 G3): node-copy loop mutualized into
        // `copy_all_nodes_into` and the redundancy check into
        // `edge_is_redundant` (byte-for-byte identical in both variants).
        // The re-link loop stays inline on purpose: unsorted order,
        // `let _ =` error ignoring and the `E::default()` fallback on a
        // missing weight entry are the infallible contract —
        // `try_transitive_reduction` re-links in sorted order and fails
        // closed with `MissingWeight`.
        self.copy_all_nodes_into(&mut out);
        for &id in self.nodes.keys() {
            for &c in self.children(id) {
                // keep edge id->c only if no other path id->...->c exists,
                // i.e. no other child w of id reaches c
                if !self.edge_is_redundant(id, c) {
                    if let Some(w) = self.weights.get(&(id, c)) {
                        let _ = out.link_weighted(id, c, w.clone());
                    } else {
                        let _ = out.link(id, c);
                    }
                }
            }
        }
        out
    }

    /// Fail-closed variant of [`Graph::transitive_reduction`] (P1 MR 3,
    /// plan note 111 item F): same redundancy check (early-exit BFS
    /// reachability, polynomial on any input), but incoherent input is
    /// **refused** instead of silently defaulted — a kept link without a
    /// weight entry returns [`LinkError::MissingWeight`] and a rejected
    /// re-application (e.g. `NodeNotFound` on a dangling child, `Cycle` on
    /// an incoherent source) propagates its [`LinkError`]. Nodes and
    /// children are re-applied in sorted order so the first error witness
    /// is deterministic.
    ///
    /// Boundary: like [`Graph::try_filter`], this does not replace
    /// [`Graph::validate_global`] and adds no `C: GlobalConstraints` bound.
    pub fn try_transitive_reduction(&self) -> Result<Graph<C, N, E, Ix>, LinkError<Ix>>
    where
        N: Clone,
        E: Clone + Default,
    {
        let mut out = Graph::new();
        // MR-6c (note 119 G3): node-copy loop mutualized into
        // `copy_all_nodes_into` and the redundancy check into
        // `edge_is_redundant` (see `transitive_reduction`). The re-link
        // loop stays inline on purpose: sorted ids/children give a
        // deterministic first-error witness and `?` / `MissingWeight` are
        // the fail-closed contract.
        self.copy_all_nodes_into(&mut out);
        let mut ids: Vec<Ix> = self.nodes.keys().copied().collect();
        ids.sort_unstable();
        for id in ids {
            let mut children: Vec<Ix> = self.children(id).to_vec();
            children.sort_unstable();
            for c in children {
                // keep edge id->c only if no other path id->...->c exists,
                // i.e. no other child w of id reaches c
                if self.edge_is_redundant(id, c) {
                    continue;
                }
                match self.weights.get(&(id, c)) {
                    Some(w) => out.link_weighted(id, c, w.clone())?,
                    None => {
                        return Err(LinkError::MissingWeight {
                            origin: id,
                            destination: c,
                        });
                    }
                }
            }
        }
        Ok(out)
    }

    /// Audit of the multitree invariants; returns the list of problems found
    /// (empty = healthy). Checks: acyclicity, no diamonds, unique path
    /// between comparable nodes (equivalent to no diamond, Kirsh CHI'94), and
    /// that every link endpoint exists.
    /// Ref: arXiv:1709.05709 (diamond detection in multitrees).
    #[must_use]
    pub fn check_invariants(&self) -> Vec<String>
    where
        C: UniquePath,
    {
        let mut problems = Vec::new();
        // Chantier A3 (lot A3-1, arbitrage 2026-12-30 « cache local des
        // slices ») : itérer `adj` directement — invariant dense (clés ==
        // nœuds, maintenue par construction) — au lieu d'un get HashMap par
        // nœud via children()/parents(). Sémantique préservée : un nœud sans
        // entrée adj (incohérent, impossible par les chemins publics) ne
        // produisait déjà aucun problème (slice vide) ; l'ordre de collecte
        // n'est pas contractuel (Vec<String>, tests en .any() — l'itération
        // HashMap de nodes.keys() ne l'était déjà pas).
        for (id, a) in &self.adj {
            for &c in &a.children {
                if !self.nodes.contains_key(&c) {
                    problems.push(format!("node {id} has missing child {c}"));
                }
            }
            for &p in &a.parents {
                if !self.nodes.contains_key(&p) {
                    problems.push(format!("node {id} has missing parent {p}"));
                }
            }
        }
        if !problems.is_empty() {
            // traversal is unreliable with dangling links; report and stop
            return problems;
        }
        if self.has_back_edge() {
            problems.push("cycle detected (back edge)".to_string());
        }
        if self.has_diamond() {
            problems.push("diamond detected (two directed paths between two nodes)".to_string());
        }
        problems
    }

    /// Validate the whole graph against its constraint set `C`: the
    /// structural checks ([`crate::validation`]: node storage, adjacency
    /// symmetry, weights, acyclicity) then the constraint-specific rules
    /// ([`GlobalConstraints`]: diamond for [`crate::constraints::Multitree`],
    /// domain rule for [`crate::constraints::DateRooted`], nothing for
    /// [`crate::constraints::Dag`]).
    ///
    /// Structured alternative to [`Graph::check_invariants`] (which stays
    /// unchanged): returns the **first** violation as a [`ValidationError`]
    /// with a witness when possible, never panics on incoherent input (e.g.
    /// deserialized without validation), and does **not** touch the
    /// incremental closure (dormant by default, explicit
    /// [`Graph::try_rebuild_closure`] opt-in — the future `GraphBuilder` will
    /// apply the closure policy at `build()` time).
    ///
    /// Complexities: storage and adjacency checks are expected O(V + E); the
    /// weight check is O(E log E) (keys sorted for a deterministic witness);
    /// acyclicity is O(V log V + E) (DFS starts sorted for a deterministic
    /// witness); diamond detection is O(R · (V + E)) worst case with R roots
    /// (one DFS per root).
    pub fn validate_global(&self) -> Result<(), ValidationError<Ix>>
    where
        C: GlobalConstraints,
    {
        crate::validation::validate_structure(self)?;
        C::check_global(self)
    }

    /// One bottom-up pass of WL-style labelling: each node's label hashes its
    /// (name, alias) and the **sorted** labels of its children. On a tree or
    /// multitree a single post-order pass is already canonical (AHU-style),
    /// O(V + E log E). Since the bidirectional-WL rework the canonical hashes
    /// below use `wl_bidir_colors` instead; this helper now only feeds
    /// `dfs_sequence_hash`.
    fn bottom_up_labels(&self) -> HashMap<Ix, u64> {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut label: HashMap<Ix, u64> = HashMap::new();
        // topological_order is parents-first; reversed = children-first (post-order)
        for id in self.topological_order().into_iter().rev() {
            // get(), not indexing: never panic on an incoherent graph
            let Some(n) = self.nodes.get(&id) else {
                continue;
            };
            let mut h = DefaultHasher::new();
            n.label_hash(&mut h);
            // get(), not indexing: dangling child ids are ignored rather
            // than panicking (they are reported by check_invariants)
            let mut child_labels: Vec<u64> = self
                .children(id)
                .iter()
                .filter_map(|c| label.get(c).copied())
                .collect();
            child_labels.sort_unstable();
            child_labels.hash(&mut h);
            label.insert(id, h.finish());
        }
        label
    }

    /// Bidirectional 1-WL colour refinement, shared by
    /// [`Graph::canonical_hash`] and [`Graph::canonical_hash_fast`]: the
    /// initial colour of each node is its `label_hash` (name, alias); each
    /// round sets `next[v] = H(color[v], sorted parent colours, sorted child
    /// colours)`. At most `max_rounds` rounds run, stopping early if the
    /// colouring reaches a fixpoint (defensive break — a fixpoint is stable
    /// under further rounds, so this only saves work).
    ///
    /// Adjacency is read via `Graph::parents`/`Graph::children` (chantier A2:
    /// empty slice for unknown ids, never panics); dangling parent/child ids
    /// are ignored by the `color.get` filter (they are reported by
    /// [`Graph::check_invariants`]).
    fn wl_bidir_colors(&self, max_rounds: usize) -> HashMap<Ix, u64> {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let ids = self.all_ids();
        let mut color: HashMap<Ix, u64> = ids
            .iter()
            .map(|&id| {
                let n = &self.nodes[&id];
                let mut h = DefaultHasher::new();
                n.label_hash(&mut h);
                (id, h.finish())
            })
            .collect();
        for _ in 0..max_rounds.max(1) {
            let mut next: HashMap<Ix, u64> = HashMap::with_capacity(ids.len());
            for &id in &ids {
                // Chantier A2: adjacency via Graph::parents/children (empty
                // slice for unknown ids, never panics); dangling ids are
                // ignored by the color.get filter (reported by
                // check_invariants)
                let mut parent_colors: Vec<u64> = self
                    .parents(id)
                    .iter()
                    .filter_map(|p| color.get(p).copied())
                    .collect();
                parent_colors.sort_unstable();
                let mut child_colors: Vec<u64> = self
                    .children(id)
                    .iter()
                    .filter_map(|c| color.get(c).copied())
                    .collect();
                child_colors.sort_unstable();
                let mut h = DefaultHasher::new();
                color[&id].hash(&mut h);
                parent_colors.hash(&mut h);
                child_colors.hash(&mut h);
                next.insert(id, h.finish());
            }
            if next == color {
                break;
            }
            color = next;
        }
        color
    }

    /// Fast canonical hash: **2 rounds of bidirectional WL refinement** —
    /// each round hashes the node's colour with the sorted colours of its
    /// parents *and* its children (see [`Graph::canonical_hash`]) — instead
    /// of iterating WL to its fixpoint (up to `n` rounds). Same invariance as
    /// [`Graph::canonical_hash`] (under id renumbering and neighbour order)
    /// and the same documented WL-1 limit (the biregular n=8 pair of
    /// `tests/hash_wl.rs` still collides), at O(V + E log E) for the 2 rounds.
    #[must_use]
    pub fn canonical_hash_fast(&self) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let color = self.wl_bidir_colors(2);
        let mut finals: Vec<u64> = color.values().copied().collect();
        finals.sort_unstable();
        let mut h = DefaultHasher::new();
        finals.hash(&mut h);
        h.finish()
    }

    /// DFS-sequence hash: pre-order traversal from the roots (sorted by label),
    /// emitting one number per visited node = hash(label, child count) — a
    /// straight chain yields a simple monotonic run, a bifurcation is marked by
    /// the child count > 1, leaves by 0. The hash of the full sequence is the
    /// structural fingerprint. Requires a unique path between comparable nodes
    /// (the multitree unfolding is then a finite tree).
    #[must_use]
    pub fn dfs_sequence_hash(&self) -> u64
    where
        C: UniquePath,
    {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let label = self.bottom_up_labels();
        let mut roots = self.root_ids();
        roots.sort_by_key(|r| label.get(r).copied().unwrap_or(0));
        let mut stack: Vec<Ix> = roots.into_iter().rev().collect();
        let mut visited: HashSet<Ix> = HashSet::new();
        let mut seq: Vec<u64> = Vec::new();
        while let Some(id) = stack.pop() {
            if !visited.insert(id) {
                continue; // cross-link: already encoded once via its label
            }
            // never panic on an incoherent graph: an id without a payload
            // contributes nothing beyond its (absent) label
            if !self.nodes.contains_key(&id) {
                continue;
            }
            let mut h = DefaultHasher::new();
            label.get(&id).copied().unwrap_or(0).hash(&mut h);
            self.children(id).len().hash(&mut h);
            seq.push(h.finish());
            let mut kids = self.children(id).to_vec();
            kids.sort_by_key(|c| label.get(c).copied().unwrap_or(0));
            for c in kids.into_iter().rev() {
                stack.push(c);
            }
        }
        let mut h = DefaultHasher::new();
        seq.hash(&mut h);
        h.finish()
    }

    /// Canonical hash of the multitree, invariant under node-id renumbering
    /// and neighbour order: **bidirectional 1-WL** (Weisfeiler & Lehman, 1968)
    /// colour refinement — initial colour = `label_hash(name, alias)` (so the
    /// hash compares structure *and* names), then each round sets
    /// `next[v] = H(color[v], sorted parent colours, sorted child colours)`,
    /// for at most `n` rounds (`n` = node count); the loop stops early only
    /// on a fixpoint (defensive break, generically never taken). The returned
    /// hash is `H(sorted final colours)`.
    ///
    /// Documented limit: no 1-WL variant is adequate in general — the
    /// biregular pair at n=8 (alternating C8 vs 2×C4, see `tests/hash_wl.rs`)
    /// gets the same hash under every WL-1 refinement, this one included.
    #[must_use]
    pub fn canonical_hash(&self) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let color = self.wl_bidir_colors(self.nodes.len());
        let mut final_colors: Vec<u64> = color.values().copied().collect();
        final_colors.sort_unstable();
        let mut h = DefaultHasher::new();
        final_colors.hash(&mut h);
        h.finish()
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

    /// Incremental transitive-closure update for a freshly added edge
    /// `origin -> dest`: every node that reaches `origin` now also reaches
    /// `dest` and everything `dest` reaches (and symmetrically for `anc`).
    #[cfg(not(feature = "unchecked"))]
    fn update_closure_on_link(&mut self, origin: Ix, dest: Ix) -> bool {
        if !self.closure_fresh() {
            return false; // stale (e.g. after deserialization): checks fall back
        }
        // S = {dest} ∪ desc[dest]
        let mut s = self.desc.get(&dest).cloned().unwrap_or_default();
        s.insert(dest);
        // A = {origin} ∪ anc[origin]
        let mut a = self.anc.get(&origin).cloned().unwrap_or_default();
        a.insert(origin);
        // for x in A: desc[x] |= S
        let xs: Vec<Ix> = a.iter().copied().collect();
        for x in xs {
            self.desc.entry(x).or_default().extend(s.iter().copied());
        }
        // for y in S: anc[y] |= A
        for y in &s {
            self.anc.entry(*y).or_default().extend(a.iter().copied());
        }
        true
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

    /// Contracts node `merge` into node `keep`: `merge` is removed and all
    /// its incident edges are redirected to `keep` (parents `p→merge` become
    /// `p→keep`, children `merge→c` become `keep→c`, weights preserved).
    ///
    /// Semantics (networkx `contracted_nodes` with `self_loops=False`):
    /// - edges **between** `keep` and `merge` (either direction) become
    ///   self-loops and are **dropped**;
    /// - a redirected edge that **already exists** (same endpoints) is
    ///   skipped — the existing edge is kept, weights are not summed;
    /// - the payload of `keep` is kept as-is (payload-level merging is
    ///   domain-specific and out of scope).
    ///
    /// **Atomic and constraint-checked**: the contraction runs on a clone
    /// and every redirected link is validated with the graph's `Constraints`
    /// (a contraction can create a cycle or a diamond); on any violation
    /// [`ContractError::InvalidLink`] is returned and `self` is left
    /// **unchanged**. An incident link without a weight entry (incoherent
    /// input) is also refused ([`LinkError::MissingWeight`]) instead of
    /// being silently dropped. O(V + E) plus the validation cost of the
    /// redirected links.
    pub fn contract_nodes(&mut self, keep: Ix, merge: Ix) -> Result<(), ContractError<Ix>>
    where
        N: Clone,
        E: Clone,
    {
        if keep == merge {
            return Err(ContractError::SameNode(keep));
        }
        if !self.nodes.contains_key(&keep) {
            return Err(ContractError::NodeNotFound(keep));
        }
        if !self.nodes.contains_key(&merge) {
            return Err(ContractError::NodeNotFound(merge));
        }
        // capture merge's incident edges (sorted for determinism) before
        // removal, weights included. Fail-closed: an incident link without
        // a weight entry (incoherent input) is refused instead of being
        // silently skipped. Edges between `keep` and `merge` are dropped by
        // semantics (self-loops) and need no weight lookup.
        let mut parents: Vec<Ix> = self.parents(merge).to_vec();
        let mut children: Vec<Ix> = self.children(merge).to_vec();
        parents.sort_unstable();
        children.sort_unstable();
        let mut parent_weights: Vec<(Ix, E)> = Vec::with_capacity(parents.len());
        for &p in &parents {
            if p == keep {
                continue; // keep↔merge edge: self-loop, dropped
            }
            let Some(w) = self.weights.get(&(p, merge)) else {
                return Err(ContractError::InvalidLink(LinkError::MissingWeight {
                    origin: p,
                    destination: merge,
                }));
            };
            parent_weights.push((p, w.clone()));
        }
        let mut child_weights: Vec<(Ix, E)> = Vec::with_capacity(children.len());
        for &c in &children {
            if c == keep {
                continue; // self-loop, dropped
            }
            let Some(w) = self.weights.get(&(merge, c)) else {
                return Err(ContractError::InvalidLink(LinkError::MissingWeight {
                    origin: merge,
                    destination: c,
                }));
            };
            child_weights.push((c, w.clone()));
        }

        // clone-on-write: any validation failure leaves self unchanged
        let mut g = self.clone();
        g.remove_node(merge).map_err(ContractError::InvalidLink)?;
        for (p, w) in parent_weights {
            match g.link_weighted(p, keep, w) {
                Ok(()) => {}
                Err(LinkError::AlreadyExists) => {} // duplicate: keep existing
                Err(e) => return Err(ContractError::InvalidLink(e)),
            }
        }
        for (c, w) in child_weights {
            match g.link_weighted(keep, c, w) {
                Ok(()) => {}
                Err(LinkError::AlreadyExists) => {} // duplicate: keep existing
                Err(e) => return Err(ContractError::InvalidLink(e)),
            }
        }
        *self = g;
        Ok(())
    }

    /// Disjoint union of `self` and `other`: a new graph containing every
    /// node and link of both, with payloads and weights cloned.
    ///
    /// **Id sets must be disjoint** ([`UnionError::NodeIdConflict`]
    /// otherwise, reporting the smallest conflicting id for determinism) — for conflict-renaming merges see [`Graph::meld`]
    /// (specialized to `Node` payloads under `UniquePath`). Every link of
    /// `other` is re-applied through the usual validation on the combined
    /// graph: the union is **fail-closed** ([`UnionError::InvalidLink`], no
    /// partial result), including a link of `other` without a weight entry
    /// ([`LinkError::MissingWeight`]) — never silently dropped or given a
    /// default weight. With disjoint id sets and individually valid inputs
    /// the combined graph is always valid (no path can span both graphs),
    /// so the validation mainly protects against incoherent (e.g.
    /// unvalidated-import) inputs.
    ///
    /// Ref: networkx `disjoint_union`.
    pub fn union(&self, other: &Graph<C, N, E, Ix>) -> Result<Graph<C, N, E, Ix>, UnionError<Ix>>
    where
        N: Clone,
        E: Clone,
    {
        // smallest conflicting id, for a deterministic error
        let mut conflict: Option<Ix> = None;
        for &id in other.nodes().keys() {
            if self.nodes.contains_key(&id) && conflict.is_none_or(|c| id < c) {
                conflict = Some(id);
            }
        }
        if let Some(id) = conflict {
            return Err(UnionError::NodeIdConflict(id));
        }
        let mut g = self.clone();
        // MR-6c élargi (note 119 G3): node-copy loop kept inline on purpose
        // — it iterates `other`'s nodes into a `self.clone()` base, a
        // different shape from `copy_ids_into` (used by
        // `intersection`/`difference`).
        for (&id, n) in other.nodes() {
            let mut n2 = n.clone();
            // chantier A2: no adjacency in the payload to clear — `add_node`
            // inserts a fresh empty `adj` entry, rebuilt by link_weighted below
            n2.set_id(id);
            g.add_node(n2);
        }
        // deterministic link order (ascending endpoints); adjacency is the
        // link source of truth and every link must carry its weight entry —
        // a weightless link of `other` (incoherent input) is refused with
        // LinkError::MissingWeight instead of being silently dropped. Edges
        // are sorted before any check so the first error is deterministic.
        let mut edge_list: Vec<(Ix, Ix)> = Vec::new();
        for &a in other.nodes().keys() {
            for &b in other.children(a) {
                edge_list.push((a, b));
            }
        }
        // MR-6c élargi (note 119 G3): sorted fail-closed re-application
        // mutualized into `reapply_edges_fail_closed` (shared with
        // `intersection`/`difference`); `union` differs only by the weight
        // source (`other`) and the error wrapping, both explicit here.
        // The edge-SELECTION loop above stays inline (all of `other`'s
        // links).
        Self::reapply_edges_fail_closed(&mut g, other, edge_list)
            .map_err(UnionError::InvalidLink)?;
        Ok(g)
    }

    /// Intersection of `self` and `other`: a new graph containing the nodes
    /// present in **both** graphs (by id) and the links present in both
    /// (same `(origin, dest)` pair). Payloads and weights are cloned from
    /// `self` (documented choice: `self` wins on shared elements).
    ///
    /// The result is a subgraph of `self` (and of `other`), so it is always
    /// valid when both inputs are: links are re-applied through
    /// [`Graph::link_weighted`] in ascending endpoint order (deterministic),
    /// which can only fail on **incoherent** inputs (e.g. unvalidated
    /// imports) — fail-closed, no partial result ([`LinkError`]).
    ///
    /// Ref: networkx `intersection`.
    pub fn intersection(
        &self,
        other: &Graph<C, N, E, Ix>,
    ) -> Result<Graph<C, N, E, Ix>, LinkError<Ix>>
    where
        N: Clone,
        E: Clone,
    {
        let mut g: Graph<C, N, E, Ix> = Graph::new();
        // common nodes, ascending id order (deterministic), payloads from self
        let mut common: Vec<Ix> = self
            .nodes()
            .keys()
            .filter(|id| other.nodes().contains_key(*id))
            .copied()
            .collect();
        common.sort_unstable();
        // MR-6c élargi (note 119 G3): node-copy loop mutualized into
        // `copy_ids_into` (byte-for-byte identical in `difference`).
        self.copy_ids_into(&mut g, &common);
        // common links (same endpoint pair in both graphs), weights from self.
        // Adjacency is the link source of truth on both sides; a common link
        // without a weight entry in `self` (incoherent input) is refused
        // instead of being silently dropped. Edges are sorted before any
        // check so the first error is deterministic.
        let mut edge_list: Vec<(Ix, Ix)> = Vec::new();
        for &a in self.nodes().keys() {
            for &b in self.children(a) {
                if other.has_child(a, b) {
                    edge_list.push((a, b));
                }
            }
        }
        // MR-6c élargi (note 119 G3): sorted fail-closed re-application
        // mutualized into `reapply_edges_fail_closed` (byte-for-byte
        // identical tail in `difference`; `union` reuses it with
        // weights_source = other + UnionError mapping). The edge-SELECTION
        // loop above stays inline: it encodes the intersection semantics.
        Self::reapply_edges_fail_closed(&mut g, self, edge_list)?;
        Ok(g)
    }

    /// Difference of `self` and `other`: a new graph containing the nodes
    /// of `self` **absent** from `other` (by id), and the links of `self`
    /// whose both endpoints survive. Payloads and weights are cloned from
    /// `self`.
    ///
    /// Note: a link of `self` between surviving endpoints cannot exist in
    /// `other` (otherwise `other` would contain those endpoints, which would
    /// then not survive) — so filtering on surviving endpoints is the whole
    /// semantics on coherent inputs.
    ///
    /// The result is a subgraph of `self`, so it is always valid when
    /// `self` is: links are re-applied through [`Graph::link_weighted`] in
    /// ascending endpoint order (deterministic), which can only fail on
    /// **incoherent** inputs — fail-closed, no partial result
    /// ([`LinkError`]).
    ///
    /// Together with [`Graph::intersection`] this partitions the **node
    /// set** of `self`: `self.difference(other)` and
    /// `self.intersection(other)` have disjoint id sets, and their
    /// [`Graph::union`] rebuilds the nodes of `self`. For **links**, a link
    /// of `self` with at least one endpoint in `other` but absent from
    /// `other`'s own links belongs to neither side (pendant links are
    /// dropped, same semantics as networkx).
    ///
    /// Ref: networkx `difference`.
    pub fn difference(
        &self,
        other: &Graph<C, N, E, Ix>,
    ) -> Result<Graph<C, N, E, Ix>, LinkError<Ix>>
    where
        N: Clone,
        E: Clone,
    {
        let mut g: Graph<C, N, E, Ix> = Graph::new();
        // nodes of self absent from other, ascending id order (deterministic)
        let mut kept: Vec<Ix> = self
            .nodes()
            .keys()
            .filter(|id| !other.nodes().contains_key(*id))
            .copied()
            .collect();
        kept.sort_unstable();
        // MR-6c élargi (note 119 G3): node-copy loop mutualized into
        // `copy_ids_into` (byte-for-byte identical in `intersection`).
        self.copy_ids_into(&mut g, &kept);
        // links of self with both endpoints surviving (see doc note above).
        // Adjacency is the link source of truth; a surviving link without a
        // weight entry (incoherent input) is refused instead of being
        // silently dropped. Edges are sorted before any check so the first
        // error is deterministic.
        let mut edge_list: Vec<(Ix, Ix)> = Vec::new();
        for &a in self.nodes().keys() {
            if other.nodes().contains_key(&a) {
                continue;
            }
            for &b in self.children(a) {
                if !other.nodes().contains_key(&b) {
                    edge_list.push((a, b));
                }
            }
        }
        // MR-6c élargi (note 119 G3): sorted fail-closed re-application
        // mutualized into `reapply_edges_fail_closed` (see `intersection`).
        // The edge-SELECTION loop above stays inline: it encodes the
        // difference semantics (surviving endpoints).
        Self::reapply_edges_fail_closed(&mut g, self, edge_list)?;
        Ok(g)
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

    /// True if the directed graph contains a back edge (a cycle). The DFS
    /// state is shared across all starts: roots first, then any unvisited
    /// node, so a cycle in a disconnected component without a root (possible
    /// in an imported/incoherent graph) is still detected.
    #[must_use]
    pub fn has_back_edge(&self) -> bool {
        self.find_cycle().is_some()
    }

    /// First directed cycle found, as a witness node on the cycle.
    /// Iterative DFS over all components (roots first, then any unvisited
    /// node, so a cycle in a rootless disconnected component is still
    /// found). `None` when the graph is acyclic. Never panics on
    /// incoherent input: dangling ids are marked finished and skipped.
    pub(crate) fn find_cycle(&self) -> Option<Ix> {
        // A back edge is an edge to a node still on the current stack
        // (gray); nodes finished by a previous start (black) are cross
        // edges, not cycles. The witness is the gray node hit by the back
        // edge — it lies on the cycle. P6 (lot 20, constat 3): the iterative
        // 3-color DFS is mutualized into `dfs3` (src/traversal.rs), shared
        // with `find_diamond` and `immediate_dominators`. Starts are sorted
        // (roots first, then any unvisited node, so rootless components are
        // still covered) and the color map is SHARED across starts: the
        // witness is deterministic for a given graph. Dangling ids are
        // marked finished so a later edge to them is not misread as a back
        // edge.
        let mut starts = self.root_ids();
        let mut rest: Vec<Ix> = self.nodes.keys().copied().collect();
        rest.sort_unstable();
        starts.extend(rest);
        self.dfs3(
            &starts,
            false,
            // A3-1 (arbitrage 2026-12-30 « cache local des slices ») : un
            // seul get HashMap par visite — `adj` directement (invariant
            // dense : clés == nœuds, donc `None` exactement pour les ids
            // pendants, comme le nodes.get d'avant ; jamais de panic sur
            // entrée incohérente, les ids pendants sont skippés). Évite le
            // double get nodes.get + children(→ adj.get) introduit par A2.
            |cur| self.adj.get(&cur).map(|a| a.children.clone()),
            |_| Some(2),
            |_, _, nxt| Some(nxt),
            |_, _, _| None,
            |_| {},
        )
    }

    /// True if the DAG contains a diamond (a node reachable by two directed
    /// paths from a common ancestor, detected as a black node revisited
    /// within a single root's DFS).
    #[must_use]
    pub fn has_diamond(&self) -> bool {
        self.find_diamond().is_some()
    }

    /// First diamond found, as a witness pair `(root, node)`: `node` is
    /// reached by two distinct directed paths from `root` (a black node
    /// revisited within a single root's DFS). `None` when the graph has no
    /// diamond. DFS starts are the roots only: meaningful on acyclic graphs
    /// (every component then has a root). Never panics on incoherent input.
    pub(crate) fn find_diamond(&self) -> Option<(Ix, Ix)> {
        // P6 (lot 20, constat 3): built on the shared 3-color DFS core `dfs3`
        // (src/traversal.rs). The color map is FRESH per root: a black node
        // revisited within a single root's DFS means two distinct directed
        // paths from that root — the witness is (root, node). Dangling ids
        // keep their gray color, so a later edge to them is a back-edge
        // skip, not a diamond.
        self.dfs3(
            &self.root_ids(),
            true,
            // A3-1 (arbitrage 2026-12-30 « cache local des slices ») : un
            // seul get HashMap par visite — `adj` directement (invariant
            // dense : clés == nœuds, donc `None` exactement pour les ids
            // pendants, comme le nodes.get d'avant ; jamais de panic sur
            // entrée incohérente, les ids pendants sont skippés). Évite le
            // double get nodes.get + children(→ adj.get) introduit par A2.
            |cur| self.adj.get(&cur).map(|a| a.children.clone()),
            |_| None,
            |_, _, _| None,
            |r, _, nxt| Some((r, nxt)),
            |_| {},
        )
    }
}

/// Allocate `count` fresh node ids, all **strictly above** every id in
/// `taken`, in ascending order (F8, vault note 119).
///
/// The allocation is computed in the **Ix space** (max over `Ix: Ord`, then
/// successors), not through `to_usize` alone: `to_usize` wraps negative ids
/// (`-1i64 as usize` is `usize::MAX`) and `from_usize` saturates at the
/// type's max, so a `usize`-space maximum makes every fresh id collide with
/// an existing one — and the raw node insertion being an unconditional
/// `HashMap::insert`, the collision silently **replaces** the existing node
/// (data loss with `Ok` returned, or a `SelfLoop` when a link is remapped
/// onto itself).
///
/// Returns [`LinkError::IdSpaceExhausted`] when no id above the current
/// maximum exists (`max == Ix::MAX`) or can be computed (max ≥ 0 not
/// representable as `usize` — exotic 32-bit targets with `i64`/`u64` ids).
///
/// Relies on the documented [`IndexType::from_usize`] contract (saturating
/// at the type's max): `from_usize(usize::MAX)` is the type's maximum and
/// `from_usize(0)` is zero.
fn allocate_fresh_ids<Ix: IndexType>(
    taken: &HashSet<Ix>,
    count: usize,
) -> Result<Vec<Ix>, LinkError<Ix>> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let zero = Ix::from_usize(0);
    let ix_max = Ix::from_usize(usize::MAX);
    // Starting point of the monotone scan, in usize space.
    let mut k: usize = match taken.iter().max().copied() {
        None => 0,
        Some(m) if m == ix_max => {
            return Err(LinkError::IdSpaceExhausted { max_id: m });
        }
        // All taken ids are negative: zero is above every one of them.
        Some(m) if m < zero => 0,
        Some(m) => {
            if !m.is_representable_as_index() {
                // m ≥ 0 but not representable as usize (32-bit targets with
                // i64/u64 ids): from_usize cannot produce an id above m.
                return Err(LinkError::IdSpaceExhausted { max_id: m });
            }
            // m != ix_max and representable → to_usize(m) < usize::MAX.
            m.to_usize() + 1
        }
    };
    let mut out: Vec<Ix> = Vec::with_capacity(count);
    while out.len() < count {
        let cand = Ix::from_usize(k);
        if taken.contains(&cand) || out.contains(&cand) {
            if cand == ix_max {
                // from_usize saturates: every further k yields ix_max,
                // already taken → exhausted.
                return Err(LinkError::IdSpaceExhausted { max_id: ix_max });
            }
        } else {
            out.push(cand);
        }
        match k.checked_add(1) {
            Some(nk) => k = nk,
            None => {
                // k == usize::MAX was the last representable step.
                if out.len() < count {
                    return Err(LinkError::IdSpaceExhausted { max_id: ix_max });
                }
                break;
            }
        }
    }
    Ok(out)
}

/// Domain-specific operations available when the payload is the task [`Node`]
/// (completion status, backpropagation, name-based sorting, subtree
/// duplication, meld).
impl<C: Constraints, E, Ix: IndexType> Graph<C, Node<Ix>, E, Ix> {
    /// Deep-copies the subtree rooted at `src` and grafts the copy under
    /// `new_parent`; returns the id of the copy's root. The copy gets fresh ids
    /// (max id + 1, ...), keeps names/aliases but not completion state (a copied
    /// task starts incomplete). The graft link is validated like any other
    /// (`validate_new_link`): cycle/diamond errors are returned unchanged.
    /// Fresh ids are allocated in the Ix space, strictly above every id of
    /// `self` (F8, note 119); when no such id exists (maximum id == `Ix::MAX`)
    /// the operation fails with [`LinkError::IdSpaceExhausted`] and `self` is
    /// left unchanged.
    ///
    /// Internal links of the copy keep their **original weights**, read from
    /// `self` (not from an induced subgraph): a link without a weight entry
    /// (incoherent input) is refused with [`LinkError::MissingWeight`]
    /// instead of silently receiving `E::default()`. The only `E::default()`
    /// weight in this operation is the **new graft edge** `new_parent ->
    /// copy(src)`, which has no original weight to preserve.
    /// Ref: Furnas & Zacks, CHI'94 ("enriching and reusing hierarchical
    /// structure" — sharing subtrees between parents).
    pub fn duplicate_subtree(&mut self, src: Ix, new_parent: Ix) -> Result<Ix, LinkError<Ix>>
    where
        E: Clone + Default,
    {
        if self.get(src).is_none() {
            return Err(LinkError::NodeNotFound(src));
        }
        // Member ids: src plus its exact (on-the-fly) descendant set,
        // sorted — the fresh ids are assigned in this order, as before.
        let mut member_ids: Vec<Ix> = vec![src];
        member_ids.extend(self.descendant_ids(src));
        member_ids.sort_unstable();
        member_ids.dedup();
        let member_set: HashSet<Ix> = member_ids.iter().copied().collect();

        // Collect the internal links with their weights from the ORIGINAL
        // graph. Member ids are sorted and children are sorted before any
        // check, so the first reported error is deterministic, with the
        // witness in the original id space. Fail-closed on a weightless
        // link; children outside the member set (only possible on an
        // incoherent graph) are skipped, like the previous induced-subgraph
        // behaviour.
        let mut links: Vec<(Ix, Ix, E)> = Vec::new();
        for &old in &member_ids {
            if !self.nodes.contains_key(&old) {
                continue;
            }
            let mut children: Vec<Ix> = self.children(old).to_vec();
            children.sort_unstable();
            for c in children {
                if !member_set.contains(&c) {
                    continue;
                }
                let Some(w) = self.weights().get(&(old, c)) else {
                    return Err(LinkError::MissingWeight {
                        origin: old,
                        destination: c,
                    });
                };
                links.push((old, c, w.clone()));
            }
        }

        let mut id_map: HashMap<Ix, Ix> = HashMap::with_capacity(member_ids.len());
        // Fresh ids for the copy (F8, vault note 119): allocated in the
        // **Ix space**, strictly above every id of `self`, assigned in the
        // sorted member order (as before) — previously computed via
        // `to_usize` (wraps negative ids, and `max + 1` could overflow) +
        // `from_usize` (saturates), which made fresh ids collide and
        // silently replace existing nodes. Fail-closed:
        // `IdSpaceExhausted` leaves `self` unchanged.
        let taken: HashSet<Ix> = self.nodes.keys().copied().collect();
        let fresh_ids = allocate_fresh_ids(&taken, member_ids.len())?;
        for (i, &old) in member_ids.iter().enumerate() {
            let Some(&new) = fresh_ids.get(i) else {
                // unreachable: allocate_fresh_ids returns exactly count ids
                return Err(LinkError::IdSpaceExhausted { max_id: old });
            };
            id_map.insert(old, new);
        }
        // The copy gets fresh ids, so the graft link cannot create a cycle or a
        // diamond; only check that the parent exists (final link() validates).
        if self.get(new_parent).is_none() {
            return Err(LinkError::NodeNotFound(new_parent));
        }
        // Snapshot the payloads to copy BEFORE the transaction starts
        // (the transaction mutably borrows self): (fresh id, name, alias,
        // created). Completion state is deliberately not copied.
        let mut copies: Vec<(Ix, String, Option<String>, i64)> =
            Vec::with_capacity(member_ids.len());
        for old in &member_ids {
            let Some(n) = self.get(*old) else { continue };
            copies.push((id_map[old], n.name.clone(), n.alias.clone(), n.created));
        }

        // Atomic since the transaction MVP (phase 3): copies and links are
        // applied to a working clone and committed only if every link
        // validates — a mid-operation failure (e.g. the graft link rejected
        // by DateRooted on a date-named copy) leaves `self` unchanged.
        let mut tx = self.transaction();
        for (new_id, name, alias, created) in copies {
            tx.add_node_raw(Node {
                id: new_id,
                name,
                alias,
                created,
                completed: None,
            });
        }
        for (a, b, w) in links {
            // Both endpoints are members by construction: the mapping is
            // total, but stay panic-free on incoherent input.
            let (Some(&ma), Some(&mb)) = (id_map.get(&a), id_map.get(&b)) else {
                return Err(LinkError::NodeNotFound(a));
            };
            tx.link_weighted(ma, mb, w)?;
        }
        // The graft edge is new: it carries E::default() (documented above).
        let Some(&copy_root) = id_map.get(&src) else {
            return Err(LinkError::NodeNotFound(src));
        };
        tx.link(new_parent, copy_root)?;
        tx.commit();
        Ok(copy_root)
    }

    /// Union of `self` with `other`, staying a strict multitree: nodes of
    /// `other` are added (keeping their id, or a fresh id on conflict), then
    /// its links are applied through the usual validation **with their
    /// original weights**. Atomic: on any link error, `self` is left
    /// unchanged and the error is returned.
    ///
    /// A link of `other` without a weight entry (incoherent input, e.g. an
    /// unvalidated import) is refused with [`LinkError::MissingWeight`]
    /// rather than silently receiving `E::default()`; the witness is
    /// reported in `other`'s original id space. Links are collected sorted
    /// before the transaction starts, so the first reported error is
    /// deterministic. Fresh ids on conflict are assigned in **ascending
    /// original-id order** of `other`'s nodes, so the merged graph is
    /// deterministic across processes (D2, MR-5). Fresh ids are allocated in
    /// the Ix space, strictly above every id present in either graph (F8,
    /// note 119); when no such id exists (maximum id == `Ix::MAX`) the
    /// operation fails with [`LinkError::IdSpaceExhausted`] and `self` is
    /// left unchanged.
    /// Ref: Demaine et al., "Confluently Persistent Tries" (meld operation),
    /// here constrained to keep the no-diamond property.
    pub fn meld(&mut self, other: &Graph<C, Node<Ix>, E, Ix>) -> Result<(), LinkError<Ix>>
    where
        C: UniquePath,
        E: Clone,
    {
        // Collect the links of `other` with their weights BEFORE creating
        // the transaction. Edges are sorted first so the first reported
        // error is deterministic, with the witness in the original id
        // space. Fail-closed on incoherent input: a dangling endpoint is
        // NodeNotFound (existing contract), an existing link without a
        // weight entry is MissingWeight.
        let mut edge_list: Vec<(Ix, Ix)> = Vec::new();
        for &id in other.nodes().keys() {
            for &c in other.children(id) {
                edge_list.push((id, c));
            }
        }
        edge_list.sort_unstable();
        let mut links: Vec<(Ix, Ix, E)> = Vec::with_capacity(edge_list.len());
        for (a, b) in edge_list {
            if !other.nodes().contains_key(&b) {
                return Err(LinkError::NodeNotFound(b));
            }
            let Some(w) = other.weights().get(&(a, b)) else {
                return Err(LinkError::MissingWeight {
                    origin: a,
                    destination: b,
                });
            };
            links.push((a, b, w.clone()));
        }

        // Fresh ids on conflict (F8, vault note 119): allocated upfront in
        // the **Ix space**, strictly above every id present in either graph,
        // so they can never collide with a kept id — previously computed via
        // `to_usize` (wraps negative ids) + `from_usize` (saturates), which
        // made fresh ids collide and silently replace existing nodes.
        // Fail-closed: `IdSpaceExhausted` is returned before any mutation.
        let taken: HashSet<Ix> = self
            .nodes()
            .keys()
            .chain(other.nodes().keys())
            .copied()
            .collect();
        // Conflicts = ids of `other` already present in `self`. Detected
        // against `self` (not the evolving transaction): fresh ids are
        // strictly above every id of either graph, so a node of `other`
        // added earlier in the loop can never make a later id conflict.
        let conflicts: Vec<Ix> = other
            .all_ids()
            .iter()
            .copied()
            .filter(|id| self.nodes().contains_key(id))
            .collect();
        let fresh_ids = allocate_fresh_ids(&taken, conflicts.len())?;
        // Full id map upfront: kept ids map to themselves, conflicting ids
        // to their fresh id, assigned in **ascending original-id order**
        // (`all_ids` is sorted) so the merged graph is deterministic across
        // processes (D2, MR-5).
        let mut id_map: HashMap<Ix, Ix> = HashMap::with_capacity(other.nodes().len());
        for &id in other.all_ids().iter() {
            id_map.insert(id, id);
        }
        for (i, &old) in conflicts.iter().enumerate() {
            let Some(&new) = fresh_ids.get(i) else {
                // unreachable: allocate_fresh_ids returns exactly count ids
                return Err(LinkError::IdSpaceExhausted { max_id: old });
            };
            id_map.insert(old, new);
        }

        // Clone-on-write via the transaction MVP (phase 3): identical
        // behaviour to the previous hand-rolled clone — atomic on any link
        // error — now expressed through GraphTransaction.
        let mut tx = self.transaction();
        // Iterate `other`'s nodes in **ascending id order** (`all_ids` is
        // sorted); each node is added under its mapped id with its payload
        // preserved (documented behavior).
        for &id in other.all_ids().iter() {
            let Some(n) = other.nodes().get(&id) else {
                continue; // unreachable: all_ids lists exactly the node keys
            };
            let Some(&new_id) = id_map.get(&id) else {
                continue; // unreachable: id_map covers exactly all_ids
            };
            tx.add_node_raw(Node::<Ix> {
                id: new_id,
                name: n.name.clone(),
                alias: n.alias.clone(),
                created: n.created,
                completed: n.completed,
            });
        }
        for (a, b, w) in links {
            // get(), not indexing: a dangling endpoint id in `other`
            // (incoherent import) must return an error, not panic. The
            // witness stays in `other`'s original id space.
            let Some(&mapped_a) = id_map.get(&a) else {
                return Err(LinkError::NodeNotFound(a));
            };
            let Some(&mapped_b) = id_map.get(&b) else {
                return Err(LinkError::NodeNotFound(b));
            };
            tx.link_weighted(mapped_a, mapped_b, w)?;
        }
        tx.commit();
        Ok(())
    }

    /// status (see source).
    #[must_use]
    pub fn status(&self, id: Ix) -> Status {
        let Some(n) = self.get(id) else {
            return Status::Inactive;
        };
        if n.is_completed() {
            return Status::Completed;
        }
        if self
            .descendant_ids(id)
            .iter()
            .any(|&d| self.get(d).map(|x| x.is_completed()).unwrap_or(false))
        {
            return Status::InProgress;
        }
        Status::Inactive
    }

    /// Propagates completion status upward from `start`'s ancestors, exactly
    /// like the Go `backpropCompletion`: a node with at least one child is
    /// completed iff ALL its children are completed (taking the first
    /// child's completion time); otherwise it is not completed. Returns the
    /// list of (node id, new completed value) updates and applies them to
    /// the in-memory graph.
    pub fn backprop(&mut self, start: Ix) -> Vec<(Ix, Option<i64>)> {
        // Unknown start: nothing to propagate, never panic.
        if self.get(start).is_none() {
            return Vec::new();
        }
        let mut ancestors: HashSet<Ix> = HashSet::from([start]);
        ancestors.extend(self.ancestor_ids(start));

        // Kahn leaves-first over the ancestor subgraph: a node is ready once
        // all its children that are themselves ancestors have been processed.
        // MR-6b (note 119 G1): kept inline — reverse direction, ancestor-
        // subgraph restriction and `done`-set state differ from
        // `indeg_map`/`depth_map`.
        let mut child_count: HashMap<Ix, usize> = HashMap::new();
        for &a in &ancestors {
            // ancestor_ids can return dangling parent ids on an incoherent
            // graph — skip them (no entry), never panic.
            if !self.nodes.contains_key(&a) {
                continue;
            }
            child_count.insert(
                a,
                self.children(a)
                    .iter()
                    .filter(|c| ancestors.contains(c))
                    .count(),
            );
        }
        let mut queue: VecDeque<Ix> = child_count
            .iter()
            .filter(|(_, c)| **c == 0)
            .map(|(id, _)| *id)
            .collect();
        let mut order: Vec<Ix> = Vec::new();
        // `done` guarantees each node is processed at most once: on an
        // incoherent graph a node can be re-queued (saturating decrement
        // below holds the count at 0).
        let mut done: HashSet<Ix> = HashSet::new();
        while let Some(n) = queue.pop_front() {
            if !done.insert(n) {
                continue;
            }
            order.push(n);
            for &p in self.parents(n) {
                if let Some(c) = child_count.get_mut(&p) {
                    // saturating: duplicate parent backlinks on an
                    // incoherent graph must not underflow
                    *c = c.saturating_sub(1);
                    if *c == 0 {
                        queue.push_back(p);
                    }
                }
            }
        }

        let mut updates = Vec::new();
        for n in order {
            let Some(node) = self.nodes.get(&n) else {
                continue;
            };
            let children = self.children(n);
            if children.is_empty() {
                continue; // leaves keep their own completion value
            }
            // get(): a dangling child id counts as not completed
            let all_done = children.iter().all(|c| {
                self.nodes
                    .get(c)
                    .map(|n| n.completed.is_some())
                    .unwrap_or(false)
            });
            if node.completed.is_some() != all_done {
                let new_val = if all_done {
                    // first child's completion time; dangling child -> None
                    children
                        .first()
                        .and_then(|c| self.nodes.get(c))
                        .and_then(|n| n.completed)
                } else {
                    None
                };
                updates.push((n, new_val));
                if let Some(node) = self.nodes.get_mut(&n) {
                    node.completed = new_val;
                }
            }
        }
        updates
    }

    /// Sorts every node's children by natural name order (like the Go CLI's
    /// `SortNodesByName` applied before rendering).
    pub fn sort_children_by_name(&mut self) {
        self.sort_children(crate::sort::SortMode::Name);
    }

    /// Sorts every node's children according to the given sort mode.
    pub fn sort_children(&mut self, mode: crate::sort::SortMode) {
        use crate::sort::SortMode;
        let names: HashMap<Ix, String> = self
            .nodes
            .iter()
            .map(|(k, v)| (*k, v.name.clone()))
            .collect();
        let ranks: HashMap<Ix, u8> = self
            .nodes
            .keys()
            .map(|&id| {
                let r = match self.status(id) {
                    Status::Inactive => 0,
                    Status::InProgress => 1,
                    Status::Completed => 2,
                };
                (id, r)
            })
            .collect();
        // Chantier A2: the children lists live in `self.adj`, not in the payloads.
        for a in self.adj.values_mut() {
            match mode {
                SortMode::Name => a.children.sort_by(|a_id, b| {
                    // get(): a dangling child id sorts as an empty name
                    // rather than panicking in the comparator
                    let na = names.get(a_id).map(String::as_str).unwrap_or("");
                    let nb = names.get(b).map(String::as_str).unwrap_or("");
                    crate::sort::natural_cmp(na, nb)
                }),
                SortMode::Id => a.children.sort_unstable(),
                SortMode::Status => a.children.sort_by_key(|c| {
                    // get(): a dangling child id sorts as rank 0
                    ranks.get(c).copied().unwrap_or(0)
                }),
            }
        }
    }
}

/// Classifies a raw node/link list without building a graph.
///
/// This is the public raw-input counterpart of [`Graph::classify_constraints`].
/// It returns whether the structure satisfies [`crate::constraints::Multitree`],
/// only [`crate::constraints::Dag`], or contains a directed cycle, with a
/// deterministic witness for the latter two cases. A self-loop is reported as
/// a cyclic singleton.
///
/// Unlike [`crate::builder::GraphBuilder`], this classifier is **tolerant**:
/// link endpoints outside `nodes` are added to the structure, and duplicate
/// node ids and links are deduplicated. It only classifies the supplied
/// structure; it does not validate payloads or construct a validated graph.
/// Use `GraphBuilder` when fail-closed construction is required.
///
/// Disconnected structures (forests) classify as
/// [`ConstraintClass::Multitree`]: the invariants are per component and
/// connectivity is not required.
///
/// Nodes and adjacency lists are processed in ascending id order, so the result
/// is deterministic and independent of input ordering. The cycle check is
/// `O(n + e)`; diamond detection additionally computes ancestor sets in
/// topological order, as documented on [`Graph::classify_constraints`].
#[must_use]
pub fn classify_raw_structure<Ix: IndexType>(
    nodes: &[Ix],
    links: &[(Ix, Ix)],
) -> ConstraintClass<Ix> {
    classify_structure(nodes, links)
}

/// Structural constraint classification over a raw node/link list:
/// which constraint set the structure satisfies, with a witness when it
/// does not satisfy the strict multitree invariants.
///
/// Tolerates incoherent inputs (link endpoints outside the declared node
/// list are added to the node set; duplicate links are deduplicated).
/// Deterministic: nodes, parents and children are processed in ascending
/// id order, so the returned witnesses are stable across runs.
///
/// Algorithm:
/// 1. **Cycle** — Kahn's topological sort; if nodes remain, each remaining
///    node has a remaining parent (Kahn invariant), so walking up parents
///    from the smallest remaining node must loop: the loop, reversed,
///    is a witness cycle in link order.
/// 2. **Diamond** (acyclic only) — the disjoint-ancestor rule used by
///    [`Graph::link_weighted`]: a diamond exists iff some node `x` has two
///    parents `p1 != p2` whose ancestor-OR-self sets intersect; any common
///    element `a` gives two distinct paths `a -> x` (via `p1` and via
///    `p2`). Ancestor sets are computed in topological order.
/// 3. Otherwise the structure is a strict multitree.
pub(crate) fn classify_structure<Ix: IndexType>(
    nodes: &[Ix],
    links: &[(Ix, Ix)],
) -> ConstraintClass<Ix> {
    // Node set: declared nodes + link endpoints (tolerates incoherent input).
    let mut ids: Vec<Ix> = nodes.to_vec();
    for &(a, b) in links {
        ids.push(a);
        ids.push(b);
    }
    ids.sort_unstable();
    ids.dedup();

    // Adjacency, sorted and deduplicated (determinism).
    let mut children: HashMap<Ix, Vec<Ix>> = ids.iter().map(|&id| (id, Vec::new())).collect();
    let mut parents: HashMap<Ix, Vec<Ix>> = ids.iter().map(|&id| (id, Vec::new())).collect();
    for &(a, b) in links {
        if let Some(v) = children.get_mut(&a) {
            v.push(b);
        }
        if let Some(v) = parents.get_mut(&b) {
            v.push(a);
        }
    }
    for v in children.values_mut() {
        v.sort_unstable();
        v.dedup();
    }
    for v in parents.values_mut() {
        v.sort_unstable();
        v.dedup();
    }

    // 1. Cycle detection (Kahn). `topo` collects the processing order.
    let mut indeg: HashMap<Ix, usize> = ids
        .iter()
        .map(|&id| {
            let d = parents.get(&id).map_or(0, Vec::len);
            (id, d)
        })
        .collect();
    let mut queue: Vec<Ix> = ids
        .iter()
        .filter(|&&id| indeg.get(&id).copied().unwrap_or(0) == 0)
        .copied()
        .collect();
    let mut topo: Vec<Ix> = Vec::with_capacity(ids.len());
    let mut qi = 0;
    while qi < queue.len() {
        let u = queue[qi];
        qi += 1;
        topo.push(u);
        if let Some(chs) = children.get(&u) {
            for &v in chs {
                if let Some(d) = indeg.get_mut(&v) {
                    *d = d.saturating_sub(1);
                    if *d == 0 {
                        queue.push(v);
                    }
                }
            }
        }
    }

    if topo.len() < ids.len() {
        // Cycle: every unprocessed node has an unprocessed parent (Kahn
        // invariant), so walking up parents from the smallest unprocessed
        // node must loop. The walked path follows parent edges (reversed
        // links); reversing the loop segment gives the cycle in link order.
        let remaining: HashSet<Ix> = ids
            .iter()
            .filter(|id| indeg.get(*id).copied().unwrap_or(0) > 0)
            .copied()
            .collect();
        let start = remaining.iter().min().copied().unwrap_or(ids[0]);
        let mut path: Vec<Ix> = Vec::new();
        let mut pos: HashMap<Ix, usize> = HashMap::new();
        let mut cur = start;
        let cycle = loop {
            if let Some(&p) = pos.get(&cur) {
                // Loop closed: reverse the segment to get link order
                // (walk followed parent edges, i.e. reversed links).
                break path[p..].iter().rev().copied().collect::<Vec<Ix>>();
            }
            pos.insert(cur, path.len());
            path.push(cur);
            // Smallest remaining parent (parents are sorted). Unreachable
            // fallback `cur` itself: the Kahn invariant guarantees a
            // remaining parent exists for every remaining node.
            let mut next = cur;
            if let Some(ps) = parents.get(&cur) {
                for &p in ps {
                    if remaining.contains(&p) {
                        next = p;
                        break;
                    }
                }
            }
            cur = next;
        };
        return ConstraintClass::Cyclic { cycle };
    }

    // 2. Diamond detection (the graph is acyclic here) — the disjoint-ancestor
    // rule, mutualized into `disjoint_ancestors_diamond` (P6, lot 20,
    // constat 3; the same rule as `link_creates_diamond`, applied to a
    // tentative edge).
    if let Some((a, x)) = disjoint_ancestors_diamond(&ids, &parents, &topo) {
        return ConstraintClass::Dag { diamond: (a, x) };
    }

    ConstraintClass::Multitree
}

/// Disjoint-ancestor rule (diamond detection), shared by
/// [`classify_structure`] (step 2) and — specialized to a tentative edge —
/// by [`Graph::link_creates_diamond`]: a diamond exists iff some node `x`
/// has two parents `p1 != p2` whose ancestor-OR-self sets intersect; any
/// common element `a` gives two distinct paths `a -> x` (via `p1` and via
/// `p2`).
///
/// `ids` must be the sorted node list, `parents` the sorted deduplicated
/// parent lists, and `topo` a topological order of the (acyclic) graph.
/// Ancestor-OR-self sets are computed in topological order:
/// `anc[v] = {v} ∪ ⋃ anc[parents of v]`. Returns the first witness `(a, x)`
/// (smallest common ancestor of the parent pair); deterministic because
/// `ids` and the parent lists are sorted.
fn disjoint_ancestors_diamond<Ix: IndexType>(
    ids: &[Ix],
    parents: &HashMap<Ix, Vec<Ix>>,
    topo: &[Ix],
) -> Option<(Ix, Ix)> {
    // Ancestor-OR-self sets in topological order: anc[v] = {v} ∪ ⋃ parents' anc.
    let mut anc: HashMap<Ix, HashSet<Ix>> = HashMap::new();
    for &v in topo {
        let mut s = HashSet::new();
        s.insert(v);
        if let Some(ps) = parents.get(&v) {
            for &p in ps {
                if let Some(ap) = anc.get(&p) {
                    s.extend(ap.iter().copied());
                }
            }
        }
        anc.insert(v, s);
    }
    // Disjoint-ancestor rule: a diamond exists iff some node has two
    // parents whose ancestor-OR-self sets intersect.
    for &x in ids {
        let Some(ps) = parents.get(&x) else {
            continue;
        };
        for i in 0..ps.len() {
            for j in (i + 1)..ps.len() {
                let (pi, pj) = (ps[i], ps[j]);
                let common = match (anc.get(&pi), anc.get(&pj)) {
                    (Some(a), Some(b)) => a.intersection(b).min().copied(),
                    _ => None,
                };
                if let Some(a) = common {
                    return Some((a, x));
                }
            }
        }
    }
    None
}

/// Kuhn's augmenting-path step for the maximum bipartite matching on the
/// comparability graph: try to match left vertex `i`, recursively
/// re-assigning already-matched left vertices when possible. `seen`
/// marks right vertices visited during this augmentation round.
/// Deterministic: neighbours are tried in ascending order.
fn kuhn_augment(
    i: usize,
    comp: &[Vec<usize>],
    match_l: &mut [Option<usize>],
    match_r: &mut [Option<usize>],
    seen: &mut [bool],
) -> bool {
    for &j in &comp[i] {
        if seen[j] {
            continue;
        }
        seen[j] = true;
        let augmenting = match match_r[j] {
            None => true,
            Some(i2) => kuhn_augment(i2, comp, match_l, match_r, seen),
        };
        if augmenting {
            match_r[j] = Some(i);
            match_l[i] = Some(j);
            return true;
        }
    }
    false
}

/// `fmt::Write` adapter appending to the inner `String` with XML **content**
/// escaping (`&`, `<`, `>`), char by char — same output as a chained
/// `replace`, without the intermediate `String` allocation.
struct XmlContentEsc<'a>(&'a mut String);

impl fmt::Write for XmlContentEsc<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let out = &mut self.0;
        for c in s.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                c => out.push(c),
            }
        }
        Ok(())
    }
}

/// `fmt::Write` adapter for XML **attribute** values: content escapes plus
/// `"` → `&quot;` (attributes are double-quoted in the GraphML export).
struct XmlAttrEsc<'a>(&'a mut String);

impl fmt::Write for XmlAttrEsc<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let out = &mut self.0;
        for c in s.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                c => out.push(c),
            }
        }
        Ok(())
    }
}

/// `fmt::Write` adapter appending to the inner `String` with JSON string-body
/// escaping: `"`, `\`, and control chars < U+0020 (`\n`, `\r`, `\t`, else
/// `\u00XX`). A raw `write!(JsonStrEsc(&mut out), "{:?}", payload)` therefore
/// always produces valid JSON — even for a custom `Debug` impl that emits raw
/// control characters, which the previous chained `replace` (only `"` and
/// `\`) let through.
struct JsonStrEsc<'a>(&'a mut String);

impl fmt::Write for JsonStrEsc<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let out = &mut self.0;
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => {
                    const HEX: &[u8; 16] = b"0123456789abcdef";
                    let n = c as u32;
                    out.push_str("\\u00");
                    out.push(char::from(HEX[((n >> 4) & 0xF) as usize]));
                    out.push(char::from(HEX[(n & 0xF) as usize]));
                }
                c => out.push(c),
            }
        }
        Ok(())
    }
}

/// Date-node name check, all scales (D1, semantic zoom).
///
/// Recognizes every date scale shape: strict `YYYY-MM-DD`, bare year `YYYY`,
/// ISO week `YYYY-Www`, instants `YYYY-MM-DD[Tt]HH[:MM[:SS[.frac]]]` and deep
/// time `N BP` / `N ka` / `N Ma` (years / kilo-years / mega-years before
/// 1950). GEDCOM-modified names (`ABT 1900`) are **not** recognized: they
/// carry range semantics, not a scale (payloads parse them with
/// `date::scale::Stamp::parse`).
///
/// **Breaking (pre-1.0, maintainer-arbitrated 2026-12-29)**: names like
/// « 2026 » or « 2026-W03 » are now date names — `Node::is_date_node` accepts
/// them, `validate_node_name` reserves them, and `DateRooted` rejects links
/// whose destination bears such a name.
///
/// Deliberately implemented **without** the `time` crate so that the
/// "date format names are reserved" rule (`validate_node_name`) and the
/// `DateRooted` combinator behave identically in every feature
/// configuration. Calendar validation (leap years, ISO week-53 existence via
/// Sakamoto's algorithm) is hand-rolled; parity with the `time`-based
/// `date::parse_date` and `date::scale::Stamp::parse` is verified by dedicated
/// tests when the `dates` feature is enabled.
pub fn is_date_name(name: &str) -> bool {
    is_strict_day_name(name) || is_scaled_date_name(name)
}

/// Strict `YYYY-MM-DD` calendar date check (exact 10-byte shape, month 1-12,
/// day valid for the month, proleptic Gregorian leap years, year 0 included).
fn is_strict_day_name(name: &str) -> bool {
    let b = name.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let digits = |r: &[u8]| r.iter().all(|c| c.is_ascii_digit());
    if !digits(&b[0..4]) || !digits(&b[5..7]) || !digits(&b[8..10]) {
        return false;
    }
    let number = |r: &[u8]| r.iter().fold(0u32, |acc, c| acc * 10 + u32::from(c - b'0'));
    let year = number(&b[0..4]);
    let month = number(&b[5..7]);
    let day = number(&b[8..10]);
    if !(1..=12).contains(&month) || day == 0 {
        return false;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    day <= days_in_month
}

/// Multi-scale date name shapes, mirroring `date::scale::Stamp::parse`
/// (without the `time` crate): deep time, ISO week, instant, bare year.
fn is_scaled_date_name(name: &str) -> bool {
    if is_deep_time_name(name) {
        return true;
    }
    if is_iso_week_name(name) {
        return true;
    }
    let sep = name
        .find(|c: char| c.eq_ignore_ascii_case(&'T'))
        .filter(|&idx| is_strict_day_name(&name[..idx]));
    if let Some(idx) = sep {
        return is_time_of_day_name(&name[idx + 1..]);
    }
    is_bare_year_name(name)
}

/// Bare year: exactly 4 ASCII digits (`2026`).
fn is_bare_year_name(name: &str) -> bool {
    name.len() == 4 && name.bytes().all(|b| b.is_ascii_digit())
}

/// Deep time: digits + optional whitespace + unit `BP` / `ka` / `Ma`
/// (case-insensitive), non-negative integer fitting in `i64`.
fn is_deep_time_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    for suffix in ["ma", "ka", "bp"] {
        if let Some(num) = lower.strip_suffix(suffix) {
            let num = num.trim();
            return !num.is_empty()
                && num.bytes().all(|b| b.is_ascii_digit())
                && num.parse::<i64>().is_ok();
        }
    }
    false
}

/// ISO week: `YYYY-Www` (or `-w`), week 1..=weeks-in-ISO-year (52 or 53,
/// hand-rolled — see [`iso_weeks_in_year`]).
fn is_iso_week_name(name: &str) -> bool {
    let Some((y, w)) = name.split_once("-W").or_else(|| name.split_once("-w")) else {
        return false;
    };
    if y.len() != 4 || !y.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let (Ok(year), Ok(week)) = (y.parse::<i32>(), w.parse::<u8>()) else {
        return false;
    };
    (1..=iso_weeks_in_year(year)).contains(&week)
}

/// Time of day after the `T`/`t` separator, mirroring
/// `date::scale::Stamp::parse`: `HH` (hour), `HH:MM` (minute),
/// `HH:MM:SS` (second), `HH:MM:SS.frac` (sub-second, 1–9 digits).
/// Components are 1–3 digits parsing to `u8`; ranges: hour ≤ 23,
/// minute/second ≤ 59 (leap seconds refused); a fraction requires seconds.
fn is_time_of_day_name(t: &str) -> bool {
    let (hms, frac) = match t.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (t, None),
    };
    let colons = hms.matches(':').count();
    if colons > 2 || (frac.is_some() && colons < 2) {
        return false;
    }
    let mut it = hms.split(':');
    let Some(h) = it.next().and_then(|p| p.parse::<u8>().ok()) else {
        return false;
    };
    let m = match it.next() {
        Some(p) => match p.parse::<u8>() {
            Ok(v) => v,
            Err(_) => return false,
        },
        None => 0,
    };
    let s = match it.next() {
        Some(p) => match p.parse::<u8>() {
            Ok(v) => v,
            Err(_) => return false,
        },
        None => 0,
    };
    if h > 23 || m > 59 || s > 59 {
        return false;
    }
    match frac {
        None => true,
        Some(f) => !f.is_empty() && f.len() <= 9 && f.bytes().all(|b| b.is_ascii_digit()),
    }
}

/// ISO 8601 weeks in year `y` (52 or 53): 53 iff January 1st is a Thursday,
/// or a Wednesday in a leap year (proleptic Gregorian, year 0 included).
fn iso_weeks_in_year(y: i32) -> u8 {
    let jan1 = jan1_iso_weekday(y);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    if jan1 == 4 || (leap && jan1 == 3) {
        53
    } else {
        52
    }
}

/// Weekday of January 1st of year `y` (1 = Monday .. 7 = Sunday), proleptic
/// Gregorian. Sakamoto's algorithm with euclidean division so that year 0
/// (and negative years) are handled correctly.
fn jan1_iso_weekday(y: i32) -> u8 {
    let yy = i64::from(y) - 1; // January counts towards the previous year
    let w = (yy + yy.div_euclid(4) - yy.div_euclid(100) + yy.div_euclid(400) + 1).rem_euclid(7);
    // w: 0 = Sunday .. 6 = Saturday → ISO: 1 = Monday .. 7 = Sunday.
    if w == 0 { 7 } else { w as u8 }
}

/// Validate a date-scale node name (see [`is_date_name`]).
pub fn validate_date_node_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("date name is empty".to_string());
    }
    if !is_date_name(name) {
        return Err(format!("invalid date name: {name}"));
    }
    Ok(())
}

/// Node names: non-empty, at most 100 bytes (as in Go's `len`), not a date.
pub fn validate_node_name(name: &str) -> Result<(), String> {
    if is_date_name(name) {
        return Err("name reserved (date format)".to_string());
    }
    if name.is_empty() {
        return Err("name is empty".to_string());
    }
    if name.len() > 100 {
        return Err("name too long (>100 bytes)".to_string());
    }
    Ok(())
}

/// Validate an alias.
pub fn validate_node_alias(alias: &str) -> Result<(), String> {
    if alias.is_empty() {
        return Err("alias is empty".to_string());
    }
    if alias.len() > 100 {
        return Err("alias too long (>100 bytes)".to_string());
    }
    Ok(())
}

/// Today's date as `YYYY-MM-DD` in local time.
///
/// Only available with the `dates` feature (needs the `time` crate).
///
/// Fail-closed (P1 MR 2, plan note 111): propagates
/// [`date::DateError::LocalOffsetUnavailable`] instead of silently falling
/// back to UTC.
#[cfg(feature = "dates")]
pub fn today() -> Result<String, date::DateError> {
    date::today()
}

/// A tree parsed from indented text lines (for `import`), before insertion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeSpec {
    /// Node name.
    pub name: String,
    /// Child specs.
    pub children: Vec<TreeSpec>,
}

impl TreeSpec {
    /// Create an empty tree spec with the given root name.
    pub fn new(name: impl Into<String>) -> Self {
        TreeSpec {
            name: name.into(),
            children: Vec::new(),
        }
    }

    /// count (see source).
    pub fn count(&self) -> usize {
        1 + self.children.iter().map(|c| c.count()).sum::<usize>()
    }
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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod hardening_tests {
    use super::*;

    /// Chantier A2 (note 126): adjacency lives in `Graph::adj`, so the fixture
    /// helper returns the payload and its adjacency entry separately.
    fn node(id: i64, children: Vec<i64>) -> (Node, Adj<i64>) {
        (
            Node::new(id, format!("n{id}")),
            Adj {
                parents: Vec::new(),
                children,
            },
        )
    }

    /// Build a graph literal from `(payload, adjacency)` pairs (same-module
    /// test: direct access to the private `nodes`/`adj` fields).
    fn graph_from(parts: Vec<(i64, Node, Adj<i64>)>) -> Graph {
        let mut nodes = HashMap::new();
        let mut adj = HashMap::new();
        for (id, n, a) in parts {
            nodes.insert(id, n);
            adj.insert(id, a);
        }
        Graph {
            nodes,
            adj,
            weights: HashMap::new(),
            desc: HashMap::new(),
            anc: HashMap::new(),
            closure_valid: false,
            _constraints: PhantomData,
        }
    }

    /// Incoherent graph (e.g. hand-crafted or partially corrupted import):
    /// node 1 lists child 2 which does not exist. Algorithms must not panic.
    #[test]
    fn dangling_child_never_panics() {
        let (n1, a1) = node(1, vec![2, 3]);
        let (n3, a3) = node(3, vec![]);
        let g: Graph = graph_from(vec![(1, n1, a1), (3, n3, a3)]);
        assert!(!g.has_back_edge());
        assert!(!g.has_diamond());
        let problems = g.check_invariants();
        assert!(problems.iter().any(|p| p.contains("missing child 2")));
        // traversals are safe too
        let _ = g.topological_order();
        let _ = g.ancestor_ids(3);
        let _ = g.dag_longest_path_length(Some(1), |_, _| 1.0);
    }

    /// Regression (code-scanning alert #3): a cycle in a disconnected
    /// component that has no root must be detected even when another
    /// component has a root — check_invariants must not pass a cyclic graph.
    #[test]
    fn back_edge_in_disconnected_component_is_detected() {
        // Isolated root: no parents, no children.
        let (n1, a1) = node(1, vec![]);
        // Disconnected 2-cycle 2 <-> 3 with consistent parent backlinks:
        // no dangling id, and no root in this component.
        let n2 = Node::new(2, "n2");
        let a2 = Adj {
            parents: vec![3],
            children: vec![3],
        };
        let n3 = Node::new(3, "n3");
        let a3 = Adj {
            parents: vec![2],
            children: vec![2],
        };
        let g: Graph = graph_from(vec![(1, n1, a1), (2, n2, a2), (3, n3, a3)]);
        assert!(g.has_back_edge());
        let problems = g.check_invariants();
        assert!(problems.iter().any(|p| p.contains("cycle")));
    }

    /// Control: a valid multitree has no back edge and passes the audit.
    /// Built by struct literal so the test is independent of the `unchecked`
    /// feature (which skips link validation under `--all-features`).
    #[test]
    fn back_edge_absent_on_valid_multitree() {
        // 1 -> {2, 3}, 2 -> 4 : a valid multitree (no cycle, no diamond).
        let (n1, a1) = node(1, vec![2, 3]);
        let n2 = Node::new(2, "n2");
        let a2 = Adj {
            parents: vec![1],
            children: vec![4],
        };
        let n3 = Node::new(3, "n3");
        let a3 = Adj {
            parents: vec![1],
            children: vec![],
        };
        let n4 = Node::new(4, "n4");
        let a4 = Adj {
            parents: vec![2],
            children: vec![],
        };
        let g: Graph = graph_from(vec![(1, n1, a1), (2, n2, a2), (3, n3, a3), (4, n4, a4)]);
        assert!(!g.has_back_edge());
        assert!(g.check_invariants().is_empty());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod generations_and_dot_tests {
    use super::*;
    use crate::constraints::Dag;

    #[test]
    fn topological_generations_diamond() {
        // DAG with diamond: 1 -> {2,3} -> 4
        // Note: Graph<Multitree> would reject the diamond, so we use Graph<Dag>
        let mut g: Graph<Dag> = Graph::new();
        g.add_node(Node::new(1, "root"));
        g.add_node(Node::new(2, "a"));
        g.add_node(Node::new(3, "b"));
        g.add_node(Node::new(4, "leaf"));
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        g.link(2, 4).unwrap();
        g.link(3, 4).unwrap();

        let gens = g.topological_generations();
        assert_eq!(gens.len(), 3);
        assert_eq!(gens[0], vec![1]); // root
        assert_eq!(gens[1], vec![2, 3]); // middle layer
        assert_eq!(gens[2], vec![4]); // leaf (depth 2 via either path)
    }

    #[test]
    fn topological_generations_chain() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "n1"));
        g.add_node(Node::new(2, "n2"));
        g.add_node(Node::new(3, "n3"));
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();

        let gens = g.topological_generations();
        assert_eq!(gens.len(), 3);
        assert_eq!(gens[0], vec![1]);
        assert_eq!(gens[1], vec![2]);
        assert_eq!(gens[2], vec![3]);
    }

    #[test]
    fn topological_generations_empty() {
        let g: Graph = Graph::new();
        let gens = g.topological_generations();
        assert!(gens.is_empty() || (gens.len() == 1 && gens[0].is_empty()));
    }

    #[test]
    fn topological_generations_multiple_roots() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "r1"));
        g.add_node(Node::new(2, "r2"));
        g.add_node(Node::new(3, "child"));
        g.link(1, 3).unwrap();
        g.link(2, 3).unwrap();

        let gens = g.topological_generations();
        assert_eq!(gens.len(), 2);
        assert_eq!(gens[0], vec![1, 2]); // both roots, sorted by id
        assert_eq!(gens[1], vec![3]);
    }

    #[test]
    fn to_dot_basic() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "root"));
        g.add_node(Node::new(2, "child"));
        g.link(1, 2).unwrap();

        let dot = g.to_dot();
        assert!(dot.contains("digraph {"));
        assert!(dot.contains("\"1\" -> \"2\""));
        assert!(dot.contains("rankdir=TB"));
        assert!(dot.ends_with("}\n"));
    }

    #[test]
    fn to_dot_with_weights() {
        let mut g: Graph<Multitree, Node, i32> = Graph::new();
        g.add_node(Node::new(1, "a"));
        g.add_node(Node::new(2, "b"));
        g.link_weighted(1, 2, 42).unwrap();

        let dot = g.to_dot();
        assert!(dot.contains("\"1\" -> \"2\""));
        assert!(dot.contains("42"));
    }

    #[test]
    fn to_dot_empty() {
        let g: Graph = Graph::new();
        let dot = g.to_dot();
        assert!(dot.contains("digraph {"));
        assert!(dot.ends_with("}\n"));
    }

    // --- lexicographical_topological_sort ---

    #[test]
    fn lexicographical_topological_sort_by_name() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "zebra"));
        g.add_node(Node::new(2, "apple"));
        g.add_node(Node::new(3, "banana"));
        g.link(1, 3).unwrap();
        g.link(2, 3).unwrap();

        // Both 1 and 2 are roots; "apple" < "zebra" so 2 comes first
        let order = g.lexicographical_topological_sort(|n: &Node| n.name.clone());
        assert_eq!(order, vec![2, 1, 3]);
    }

    #[test]
    fn lexicographical_topological_sort_by_id() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(3, "c"));
        g.add_node(Node::new(1, "a"));
        g.add_node(Node::new(2, "b"));
        g.link(1, 3).unwrap();
        g.link(2, 3).unwrap();

        let order = g.lexicographical_topological_sort(|n: &Node| n.id);
        assert_eq!(order, vec![1, 2, 3]);
    }

    #[test]
    fn lexicographical_topological_sort_chain() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "a"));
        g.add_node(Node::new(2, "b"));
        g.add_node(Node::new(3, "c"));
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();

        let order = g.lexicographical_topological_sort(|n: &Node| n.name.clone());
        assert_eq!(order, vec![1, 2, 3]);
    }

    // --- edge_weight_mut ---

    #[test]
    fn edge_weight_mut_updates_in_place() {
        let mut g: Graph<Multitree, Node, i32> = Graph::new();
        g.add_node(Node::new(1, "a"));
        g.add_node(Node::new(2, "b"));
        g.link_weighted(1, 2, 10).unwrap();

        assert_eq!(g.edge_weight(1, 2), Some(&10));

        if let Some(w) = g.edge_weight_mut(1, 2) {
            *w = 42;
        }
        assert_eq!(g.edge_weight(1, 2), Some(&42));
    }

    #[test]
    fn edge_weight_mut_nonexistent_returns_none() {
        let mut g: Graph<Multitree, Node, i32> = Graph::new();
        g.add_node(Node::new(1, "a"));
        assert!(g.edge_weight_mut(1, 99).is_none());
    }

    // --- to_graphml ---

    #[test]
    fn to_graphml_basic() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "root"));
        g.add_node(Node::new(2, "child"));
        g.link(1, 2).unwrap();

        let xml = g.to_graphml();
        assert!(xml.contains("<graphml"));
        assert!(xml.contains("<node id=\"1\">"));
        assert!(xml.contains("<node id=\"2\">"));
        assert!(xml.contains("<edge source=\"1\" target=\"2\"/>"));
        assert!(xml.contains("</graphml>"));
    }

    #[test]
    fn to_graphml_empty() {
        let g: Graph = Graph::new();
        let xml = g.to_graphml();
        assert!(xml.contains("<graphml"));
        assert!(xml.contains("</graphml>"));
    }

    // --- to_node_link_json ---

    #[test]
    fn to_node_link_json_basic() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "root"));
        g.add_node(Node::new(2, "child"));
        g.link(1, 2).unwrap();

        let json = g.to_node_link_json();
        assert!(json.contains("\"nodes\":["));
        assert!(json.contains("\"links\":["));
        assert!(json.contains("\"id\":1"));
        assert!(json.contains("\"id\":2"));
        assert!(json.contains("\"source\":1,\"target\":2"));
    }

    #[test]
    fn to_node_link_json_empty() {
        let g: Graph = Graph::new();
        let json = g.to_node_link_json();
        assert!(json.contains("\"nodes\":[]"));
        assert!(json.contains("\"links\":[]"));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod meld_tests {
    use super::*;

    /// Regression (code-scanning alert #13): on id conflict, the node of
    /// `other` must be added with a fresh id (documented behavior) and its
    /// payload preserved; non-conflicting nodes keep their id.
    #[test]
    fn meld_conflict_gets_fresh_id_and_keeps_payload() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "self-one"));

        let mut other: Graph = Graph::new();
        other.add_node(Node::new(1, "other-one"));
        other.add_node(Node::new(2, "other-two"));
        other.link(1, 2).unwrap();

        g.meld(&other).unwrap();

        assert_eq!(g.nodes().len(), 3);
        // Conflict on id 1: self's node is untouched…
        assert_eq!(g.nodes()[&1].name, "self-one");
        // …and other's node 1 is added under a fresh id (max id 2 + 1 = 3).
        assert_eq!(g.nodes()[&3].name, "other-one");
        // Non-conflicting node keeps its id.
        assert_eq!(g.nodes()[&2].name, "other-two");
        // The link of `other` is applied through the id mapping: 3 -> 2.
        assert_eq!(g.children(3).to_vec(), vec![2]);
        assert_eq!(g.parents(2).to_vec(), vec![3]);
    }

    /// Regression (alert #13, second vector): a dangling child id in `other`
    /// must return an error, not panic — and `self` stays unchanged (atomic).
    #[test]
    fn meld_dangling_child_errors_without_panic() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "self-one"));

        // Chantier A2: adjacency in `adj`, payload via `Node::new`.
        let mut nodes = HashMap::new();
        nodes.insert(1, Node::new(1, "other-one"));
        let adj = HashMap::from([(
            1,
            Adj {
                parents: vec![],
                children: vec![99],
            },
        )]);
        let other: Graph = Graph {
            nodes,
            adj,
            weights: HashMap::new(),
            desc: HashMap::new(),
            anc: HashMap::new(),
            closure_valid: false,
            _constraints: PhantomData,
        };

        let err = g.meld(&other).unwrap_err();
        assert_eq!(err, LinkError::NodeNotFound(99));
        // Atomic: self is unchanged.
        assert_eq!(g.nodes().len(), 1);
        assert_eq!(g.nodes()[&1].name, "self-one");
    }
}

#[cfg(all(test, feature = "unchecked"))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod unchecked_tests {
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
mod lot_b_regression_tests {
    //! Regression tests for code-scanning audit lot B (alerts #2, #1/#14, #9,
    //! #7, #10, #11, #12): incoherent graphs (hand-crafted or deserialized
    //! without validation) must never cause an infinite loop, an OOM, a stack
    //! overflow or a panic. All graphs are built by struct literal so the
    //! tests are independent of the `unchecked` feature.
    use super::*;
    use crate::constraints::Dag;

    /// Chantier A2 (note 126): the fixture helper returns the payload and its
    /// adjacency entry together; `graph`/`weighted_graph` split the map into
    /// the private `nodes`/`adj` fields (same-module tests).
    fn node(id: i64, parents: Vec<i64>, children: Vec<i64>) -> (Node, Adj<i64>) {
        (Node::new(id, format!("n{id}")), Adj { parents, children })
    }

    fn split_nodes(
        nodes: HashMap<i64, (Node, Adj<i64>)>,
    ) -> (HashMap<i64, Node>, HashMap<i64, Adj<i64>>) {
        let mut adj = HashMap::new();
        let nodes = nodes
            .into_iter()
            .map(|(k, (n, a))| {
                adj.insert(k, a);
                (k, n)
            })
            .collect();
        (nodes, adj)
    }

    fn graph(nodes: HashMap<i64, (Node, Adj<i64>)>) -> Graph {
        let (nodes, adj) = split_nodes(nodes);
        Graph {
            nodes,
            adj,
            weights: HashMap::new(),
            desc: HashMap::new(),
            anc: HashMap::new(),
            closure_valid: false,
            _constraints: PhantomData,
        }
    }

    fn weighted_graph(
        nodes: HashMap<i64, (Node, Adj<i64>)>,
        weights: HashMap<(i64, i64), f64>,
    ) -> Graph<Dag, Node, f64> {
        let (nodes, adj) = split_nodes(nodes);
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

    /// Alert #2: asymmetric 2-cycle without parent backlinks — the saturating
    /// decrement held indegrees at 0 and re-queued nodes forever (OOM).
    #[test]
    fn topological_order_terminates_on_incoherent_cycle() {
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![2]));
        nodes.insert(2, node(2, vec![], vec![1]));
        let g = graph(nodes);
        let out = g.topological_order();
        let mut sorted = out.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, vec![1, 2]); // every node exactly once
    }

    /// Alert #2: consistent 2-cycle (no root in the component) — Kahn cannot
    /// emit the cycle nodes; they are appended so every node appears once.
    #[test]
    fn topological_order_appends_cycle_nodes() {
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![])); // isolated root
        nodes.insert(2, node(2, vec![3], vec![3]));
        nodes.insert(3, node(3, vec![2], vec![2]));
        let g = graph(nodes);
        assert_eq!(g.topological_order(), vec![1, 2, 3]);
    }

    /// Emission order contract: with several available roots, ties are broken
    /// by ASCENDING id (rustdoc contract) — roots {1, 2} feeding a shared
    /// child 3 must emit `[1, 2, 3]`, not the descending order a sorted
    /// Vec popped from the back would produce. Result compared as-is, no
    /// sorting before the assertion.
    #[test]
    fn topological_order_ties_broken_by_ascending_id() {
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![3]));
        nodes.insert(2, node(2, vec![], vec![3]));
        nodes.insert(3, node(3, vec![1, 2], vec![]));
        let g = graph(nodes);
        assert_eq!(g.topological_order(), vec![1, 2, 3]);
    }

    /// MR-6c (note 119 G3): the mutualized redundancy check
    /// (`edge_is_redundant`) keeps its historical semantics — in the
    /// diamond 1->2, 1->3, 2->4, 3->4, 1->4 the edge 1->4 is redundant
    /// (child 2 reaches 4) while 1->2 is not; a missing origin cannot make
    /// an edge redundant (defensive branch: callers iterate over existing
    /// nodes, and false keeps the edge so the fail-closed variant reports
    /// the incoherence instead of panicking here).
    #[test]
    fn edge_is_redundant_diamond_and_missing_origin() {
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![2, 3, 4]));
        nodes.insert(2, node(2, vec![1], vec![4]));
        nodes.insert(3, node(3, vec![1], vec![4]));
        nodes.insert(4, node(4, vec![1, 2, 3], vec![]));
        let g = graph(nodes);
        assert!(g.edge_is_redundant(1, 4));
        assert!(!g.edge_is_redundant(1, 2));
        assert!(!g.edge_is_redundant(99, 4));
    }

    /// MR-6c élargi (note 119 G3): `copy_ids_into` normalizes an
    /// incoherent key/id mismatch to the map key (`set_id`) and silently
    /// skips a missing id (defensive `get` + continue).
    #[test]
    fn copy_ids_into_normalizes_key_and_skips_missing() {
        let mut nodes = HashMap::new();
        nodes.insert(5, node(7, vec![], vec![])); // incoherent: key 5, node id 7
        let g = graph(nodes);
        let mut out: Graph = Graph::new();
        g.copy_ids_into(&mut out, &[5, 99]);
        assert_eq!(out.nodes().len(), 1); // 99 skipped
        assert_eq!(out.nodes()[&5].id(), 5); // normalized to the key
    }

    /// Axe 2 anti-dérive (note vault 124): pins the key/id normalization of
    /// `union`'s INLINE node-copy loop — a shape deliberately distinct from
    /// `copy_ids_into` (MR-6c élargi, note 119 G3): the loop iterates
    /// `other`'s nodes into a `self.clone()` base and does `set_id(id)`
    /// from the map key, so an incoherent key/id mismatch (map key 5,
    /// node id 7) is normalized to the key. This test fails if a future
    /// refactor replaces the inline loop with a helper that does not
    /// re-set the id from the key.
    #[test]
    fn union_inline_copy_normalizes_key_id_mismatch() {
        let mut nodes = HashMap::new();
        nodes.insert(5, node(7, vec![], vec![])); // incoherent: key 5, node id 7
        let other = graph(nodes);
        let g: Graph = Graph::new(); // empty graph, disjoint ids
        let out = g.union(&other).unwrap();
        assert_eq!(out.nodes().len(), 1);
        assert!(out.nodes().contains_key(&5));
        assert_eq!(out.nodes()[&5].id(), 5); // normalized to the map key
        assert!(!out.nodes().contains_key(&7));
    }

    /// MR-6c élargi (note 119 G3): `reapply_edges_fail_closed` sorts the
    /// edge list INSIDE the helper, so the first error witness is
    /// deterministic even on an unsorted input — here two weightless
    /// edges: the unsorted input would report (3,1) first, the sorted
    /// order reports (2,3).
    #[test]
    fn reapply_edges_fail_closed_sorts_before_first_error() {
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![]));
        nodes.insert(2, node(2, vec![], vec![]));
        nodes.insert(3, node(3, vec![], vec![]));
        let g = graph(nodes); // no weight entries at all
        let mut out: Graph = Graph::new();
        g.copy_ids_into(&mut out, &[1, 2, 3]);
        let err = Graph::reapply_edges_fail_closed(&mut out, &g, vec![(3, 1), (2, 3)]).unwrap_err();
        assert_eq!(
            err,
            LinkError::MissingWeight {
                origin: 2,
                destination: 3
            }
        );
    }

    /// Alert #2: generations must terminate on a cyclic graph and must not
    /// emit phantom (dangling) child ids.
    #[test]
    fn topological_generations_terminates_and_excludes_phantoms() {
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![2, 99])); // 99 dangling
        nodes.insert(2, node(2, vec![], vec![3]));
        nodes.insert(3, node(3, vec![], vec![2])); // cycle 2 <-> 3
        let g = graph(nodes);
        let generations = g.topological_generations();
        let flat: Vec<i64> = generations.iter().flatten().copied().collect();
        let mut sorted = flat.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, vec![1, 2, 3]);
        assert!(!flat.contains(&99));
    }

    /// Alert #2: same termination guarantee for the lexicographical sort.
    #[test]
    fn lexicographical_topological_sort_terminates_on_cycle() {
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![]));
        nodes.insert(2, node(2, vec![3], vec![3]));
        nodes.insert(3, node(3, vec![2], vec![2]));
        let g = graph(nodes);
        let out = g.lexicographical_topological_sort(|n: &Node| n.name.clone());
        let mut sorted = out.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, vec![1, 2, 3]);
    }

    /// Alert #2 (same pattern in `depth`): the raw `*e -= 1` underflowed on
    /// asymmetric graphs (panic in debug) and could re-queue forever.
    #[test]
    fn depth_terminates_on_incoherent_graph() {
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![2]));
        nodes.insert(2, node(2, vec![], vec![1]));
        let g = graph(nodes);
        let _ = g.depth(1);
        let _ = g.depth(2);
    }

    /// Alerts #1/#14: height recursed without a cycle guard — stack overflow
    /// on a deserialized 2-cycle. Now iterative and cycle-safe.
    #[test]
    fn height_terminates_on_cycle() {
        let mut nodes = HashMap::new();
        nodes.insert(2, node(2, vec![3], vec![3]));
        nodes.insert(3, node(3, vec![2], vec![2]));
        let g = graph(nodes);
        let _ = g.height(2);
        let _ = g.height(3);
    }

    /// Control: height is unchanged on a valid chain (1 -> 2 -> 3).
    #[test]
    fn height_unchanged_on_valid_chain() {
        let mut g: Graph = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();
        assert_eq!(g.height(1), 2);
        assert_eq!(g.height(2), 1);
        assert_eq!(g.height(3), 0);
    }

    /// Alert #7: canonical hashes indexed child labels by id — panic on a
    /// dangling child. All three hash functions must be panic-free.
    #[test]
    fn canonical_hashes_no_panic_on_dangling_child() {
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![2, 99])); // 99 dangling
        nodes.insert(2, node(2, vec![1], vec![]));
        let g = graph(nodes);
        let _ = g.canonical_hash();
        let _ = g.canonical_hash_fast();
        let _ = g.dfs_sequence_hash();
    }

    /// Alert #10: compact_ids indexed the id map directly — panic on dangling
    /// links/orphan weights, and mem::take left the graph half-renumbered
    /// after the panic. Now dangling links and orphan weights are dropped and
    /// the rebuild is transactional.
    #[test]
    fn compact_ids_drops_dangling_links_and_orphan_weights() {
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![2, 99])); // 99 dangling child
        nodes.insert(2, node(2, vec![1, 88], vec![])); // 88 dangling parent
        let mut weights = HashMap::new();
        weights.insert((1, 2), 1.5);
        weights.insert((1, 99), 2.5); // orphan: dangling destination
        weights.insert((5, 2), 3.5); // orphan: unknown origin
        let mut g = weighted_graph(nodes, weights);
        let map = g.compact_ids();
        assert_eq!(map.get(&1), Some(&0));
        assert_eq!(map.get(&2), Some(&1));
        assert_eq!(g.nodes().len(), 2);
        // dangling links dropped, real links remapped
        assert_eq!(g.children(0), &[1]);
        assert_eq!(g.parents(1), &[0]);
        // orphan weights dropped, real weight remapped
        assert_eq!(g.weights().len(), 1);
        assert_eq!(g.edge_weight(0, 1), Some(&1.5));
    }

    /// Alert #11 (vector 1): backprop on an unknown start panicked on
    /// `&self.nodes[&a]`.
    #[test]
    fn backprop_unknown_start_returns_empty() {
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![2]));
        nodes.insert(2, node(2, vec![1], vec![]));
        let mut g = graph(nodes);
        assert!(g.backprop(99).is_empty());
    }

    /// Alert #11 (vector 2): a dangling child id panicked in the
    /// `self.nodes[c]` lookup; it now counts as not completed.
    #[test]
    fn backprop_no_panic_on_dangling_child() {
        let mut nodes = HashMap::new();
        let (mut n1, a1) = node(1, vec![], vec![2, 99]); // 99 dangling
        n1.completed = Some(50);
        nodes.insert(1, (n1, a1));
        let (mut n2, a2) = node(2, vec![1], vec![]);
        n2.completed = Some(100);
        nodes.insert(2, (n2, a2));
        let mut g = graph(nodes);
        let updates = g.backprop(2);
        assert_eq!(updates, vec![(1, None)]);
        assert_eq!(g.nodes()[&1].completed, None);
    }

    /// Alert #11 (vector 3): duplicate parent backlinks made `*c -= 1`
    /// underflow (panic in debug, silent wrap in release).
    #[test]
    fn backprop_no_underflow_on_duplicate_backlinks() {
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![2]));
        let (mut n2, a2) = node(2, vec![1, 1], vec![]); // duplicate backlink
        n2.completed = Some(100);
        nodes.insert(2, (n2, a2));
        let mut g = graph(nodes);
        let updates = g.backprop(2);
        assert_eq!(updates, vec![(1, Some(100))]);
    }

    /// Alert #12: sort_children indexed the name/rank maps by child id —
    /// panic in the comparator on a dangling child.
    #[test]
    fn sort_children_no_panic_on_dangling_child() {
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![2, 99])); // 99 dangling
        nodes.insert(2, node(2, vec![1], vec![]));
        let mut g = graph(nodes);
        g.sort_children_by_name();
        g.sort_children(crate::sort::SortMode::Status);
        // structure preserved (only the order may change)
        let mut children = g.children(1).to_vec();
        children.sort_unstable();
        assert_eq!(children, vec![2, 99]);
    }

    /// MR-6a (note 119 G2): dangling-id contract of the shared BFS helpers
    /// (src/traversal.rs) — a dangling id discovered as a neighbor is
    /// included in the result but never expanded. Raw struct-literal
    /// construction: the public API validates endpoints and cannot build
    /// this graph.
    #[test]
    fn bfs_helpers_dangling_ids_included_but_not_expanded() {
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![2, 99])); // 99 dangling
        nodes.insert(2, node(2, vec![1], vec![3]));
        nodes.insert(3, node(3, vec![2], vec![99])); // 99 dangling again
        let g = graph(nodes);
        let set = g.bfs_reachable_set(1, Dir::Out);
        assert_eq!(set, HashSet::from([2, 3, 99])); // 99 included...
        let dist = g.bfs_distances(1, Dir::Out);
        assert_eq!(dist.get(&99), Some(&1)); // ...with its distance...
        assert_eq!(dist.len(), 4); // 1, 2, 3, 99 — 99 never expanded
        let anc = g.bfs_reachable_set(3, Dir::In);
        assert_eq!(anc, HashSet::from([1, 2]));
    }

    /// Alert #9: orphan weight entries (weights map never validated) created
    /// phantom edges and a predecessor cycle — unbounded path reconstruction
    /// (OOM). Orphan weights are now ignored.
    #[test]
    fn dag_longest_path_weighted_ignores_orphan_weights() {
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![]));
        nodes.insert(2, node(2, vec![], vec![]));
        let mut weights = HashMap::new();
        weights.insert((1, 2), 5.0); // orphan: no such link
        weights.insert((2, 1), 5.0); // orphan: would close a phantom cycle
        let g = weighted_graph(nodes, weights);
        let result = g.dag_longest_path_weighted(None);
        let (path, total) = result.expect("non-empty graph returns a path");
        assert_eq!(total, 0.0); // no real edge to relax
        assert_eq!(path.len(), 1); // bounded reconstruction
    }

    /// Alert #9 (hardening): on a cyclic graph the predecessor map can
    /// contain a cycle — path reconstruction must stay bounded.
    #[test]
    fn dag_longest_path_terminates_on_cycle() {
        let mut nodes = HashMap::new();
        nodes.insert(2, node(2, vec![3], vec![3]));
        nodes.insert(3, node(3, vec![2], vec![2]));
        let g = graph(nodes);
        let result = g.dag_longest_path(None, |_, _| 1.0);
        assert!(result.is_some());
        assert!(result.unwrap().0.len() <= 3); // bounded, no infinite loop
    }

    // ─── P6 dedup pinning (lot 20 audit, constats 1–3 MAJEUR) ───────────────
    // Exact witnesses of the private detectors, recorded on the PRE-refactor
    // code; the dfs3 / disjoint-ancestors mutualization must reproduce them
    // exactly (SemVer: witnesses are contractual).

    #[test]
    fn p6_pin_find_cycle_witness_values() {
        // consistent 2-cycle 2<->3 + isolated root 1: first start is the
        // root 1 (finished), then node 2 — the back edge 3->2 is found
        // while 2 is gray: witness 2.
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![]));
        nodes.insert(2, node(2, vec![3], vec![3]));
        nodes.insert(3, node(3, vec![2], vec![2]));
        let g = graph(nodes);
        assert_eq!(g.find_cycle(), Some(2));

        // rootless 3-cycle 1->2->3->1 plus chain 4->5: no root in the cycle
        // component; starts are sorted ids, 1 first; the back edge 3->1
        // hits gray 1: witness 1.
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![3], vec![2]));
        nodes.insert(2, node(2, vec![1], vec![3]));
        nodes.insert(3, node(3, vec![2], vec![1]));
        nodes.insert(4, node(4, vec![], vec![5]));
        nodes.insert(5, node(5, vec![4], vec![]));
        let g = graph(nodes);
        assert_eq!(g.find_cycle(), Some(1));

        // acyclic graph: None
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![2]));
        nodes.insert(2, node(2, vec![1], vec![]));
        let g = graph(nodes);
        assert_eq!(g.find_cycle(), None);
    }

    #[test]
    fn p6_pin_find_diamond_witness_values() {
        // classic diamond 1->{2,3}->4: 4 is black when 3->4 is examined
        // within root 1's DFS: witness (1, 4).
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![2, 3]));
        nodes.insert(2, node(2, vec![1], vec![4]));
        nodes.insert(3, node(3, vec![1], vec![4]));
        nodes.insert(4, node(4, vec![2, 3], vec![]));
        let g = graph(nodes);
        assert_eq!(g.find_diamond(), Some((1, 4)));

        // parent-ancestor diamond 1->2, 1->3, 2->3: witness (1, 3).
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![2, 3]));
        nodes.insert(2, node(2, vec![1], vec![3]));
        nodes.insert(3, node(3, vec![1, 2], vec![]));
        let g = graph(nodes);
        assert_eq!(g.find_diamond(), Some((1, 3)));

        // diamond in a second component rooted at 3: witness (3, 6).
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![2]));
        nodes.insert(2, node(2, vec![1], vec![]));
        nodes.insert(3, node(3, vec![], vec![4, 5]));
        nodes.insert(4, node(4, vec![3], vec![6]));
        nodes.insert(5, node(5, vec![3], vec![6]));
        nodes.insert(6, node(6, vec![4, 5], vec![]));
        let g = graph(nodes);
        assert_eq!(g.find_diamond(), Some((3, 6)));

        // no diamond (multitree): None
        let mut nodes = HashMap::new();
        nodes.insert(1, node(1, vec![], vec![2, 3]));
        nodes.insert(2, node(2, vec![1], vec![]));
        nodes.insert(3, node(3, vec![1], vec![]));
        let g = graph(nodes);
        assert_eq!(g.find_diamond(), None);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod lot_c_tests {
    //! Regression tests for code-scanning audit lot C (alerts #4, #6).
    use super::*;
    use crate::constraints::Dag;

    /// Alert #4: a payload whose Debug output contains XML markup must not
    /// inject elements into the GraphML export.
    #[test]
    fn to_graphml_escapes_xml_entities() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "\"><script>alert(1)</script>&"));
        g.add_node(Node::new(2, "plain"));
        g.link(1, 2).unwrap();

        let xml = g.to_graphml();
        assert!(xml.contains("&lt;script&gt;"), "xml: {xml}");
        assert!(xml.contains("&amp;"), "xml: {xml}");
        assert!(!xml.contains("<script>"), "xml: {xml}");
        assert!(!xml.contains("</script>"), "xml: {xml}");
        // the plain node and the edge are still exported
        assert!(xml.contains("<node id=\"2\">"));
        assert!(xml.contains("<edge source=\"1\" target=\"2\"/>"));
    }

    /// Direct coverage of every escaping arm of the `fmt::Write` adapters used
    /// by `to_graphml` / `to_node_link_json` (the GraphML export only feeds
    /// integer ids to `XmlAttrEsc`, so its special-char arms are not
    /// reachable through the public API — `IndexType` is not sealed, a custom
    /// `Display` could emit them).
    #[test]
    fn escape_adapters_cover_all_arms() {
        use std::fmt::Write as _;

        let mut s = String::new();
        write!(XmlContentEsc(&mut s), "a&b<c>d\"e").unwrap();
        assert_eq!(s, "a&amp;b&lt;c&gt;d\"e");

        let mut s = String::new();
        write!(XmlAttrEsc(&mut s), "a&b<c>d\"e").unwrap();
        assert_eq!(s, "a&amp;b&lt;c&gt;d&quot;e");

        let mut s = String::new();
        write!(
            JsonStrEsc(&mut s),
            "q\" bs\\ nl\n cr\r tab\t u01\u{1} u1f\u{1f} end"
        )
        .unwrap();
        assert_eq!(
            s,
            "q\\\" bs\\\\ nl\\n cr\\r tab\\t u01\\u0001 u1f\\u001f end"
        );
    }

    /// Alert #6: on a general DAG, a transitive edge must be dropped while
    /// essential edges are kept (reachability-based reduction).
    #[test]
    fn transitive_reduction_drops_transitive_edge_on_dag() {
        let mut g: Graph<Dag> = Graph::new();
        for id in 1..=4 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        g.link(2, 4).unwrap();
        g.link(3, 4).unwrap();
        g.link(1, 4).unwrap(); // transitive: 1->2->4 and 1->3->4 exist

        let tr = g.transitive_reduction();
        assert!(!tr.has_child(1, 4), "transitive edge must be dropped");
        assert!(tr.has_child(1, 2));
        assert!(tr.has_child(1, 3));
        assert!(tr.has_child(2, 4));
        assert!(tr.has_child(3, 4));
    }

    /// Alert #6: stacked skip-edges make the number of paths between two
    /// nodes exponential (Fibonacci). The old path-enumerating reduction
    /// materialized all of them; the reachability-based one stays polynomial.
    /// Chain v0..v30 with edges i->i+1 and i->i+2: exactly F(31) = 1 346 269
    /// paths from v0 to v30 (paths follow the Fibonacci recurrence
    /// p(n) = p(n-1) + p(n-2), so p(n) = F(n+1); the previous "~F(30) ~ 832k"
    /// was off by one index — F(30) = 832 040). Oracle test:
    /// `count_paths_skip_chain_matches_fibonacci_oracle` in tests/oracles.rs.
    /// The old code would take seconds to minutes here.
    #[test]
    fn transitive_reduction_exponential_paths_terminates() {
        const N: i64 = 30;
        let mut g: Graph<Dag> = Graph::new();
        for id in 0..=N {
            g.add_node(Node::new(id, format!("v{id}")));
        }
        for i in 0..N {
            g.link(i, i + 1).unwrap();
            if i + 2 <= N {
                g.link(i, i + 2).unwrap();
            }
        }

        let tr = g.transitive_reduction();
        // skip-edges are transitive (i->i+1->i+2), chain edges are essential
        assert!(tr.has_child(0, 1));
        assert!(!tr.has_child(0, 2), "skip edge must be dropped");
        assert!(tr.has_child(N - 1, N));
        assert!(!tr.has_child(N - 2, N));
        // node set preserved
        assert_eq!(tr.all_ids().len(), (N + 1) as usize);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod closure_characterization_tests {
    //! Characterization tests for the incremental transitive closure
    //! (`desc` / `anc` / `closure_valid`) — phase 0 of the builder /
    //! global-validation plan (2026-12-21), **inverted by P0 MR 2**
    //! (2026-12-27): the closure starts dormant, is activated only by an
    //! explicit `try_rebuild_closure()` (fail-closed), and `unlink` /
    //! `remove_node` / `compact_ids` / **`add_node` / `get_mut`** mark it
    //! stale **without** rebuilding it (queries then fall back to on-the-fly
    //! BFS reachability). A fresh closure can therefore never stay
    //! authoritative on a desynchronized graph.

    use super::*;
    #[cfg(not(feature = "unchecked"))]
    use crate::constraints::Dag;

    /// Chain 1 -> 2 -> ... -> n built through the public API.
    fn chain(n: i64) -> Graph {
        let mut g: Graph = Graph::new();
        for id in 1..=n {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        for id in 1..n {
            g.link(id, id + 1).unwrap();
        }
        g
    }

    #[test]
    fn new_graph_starts_with_dormant_closure() {
        let g: Graph = Graph::new();
        assert!(!g.closure_valid);
        assert!(g.desc.is_empty());
        assert!(g.anc.is_empty());
        let d: Graph = Graph::default();
        assert!(
            !d.closure_valid,
            "Default derives from the same dormant state"
        );
    }

    #[test]
    fn links_alone_do_not_activate_the_incremental_closure() {
        // From `Graph::new()`, `update_closure_on_link` refuses to run while
        // the closure is stale, so link-by-link construction never activates
        // the incremental path: checks keep falling back to BFS.
        let g = chain(4);
        assert!(!g.closure_valid, "closure must stay dormant after links");
        // ... but queries still answer correctly through the BFS fallback.
        assert!(g.reaches(1, 4));
        assert!(!g.reaches(4, 1));
        assert!(g.is_ancestor(1, 3));
    }

    #[cfg(not(feature = "unchecked"))]
    #[test]
    fn explicit_rebuild_activates_the_incremental_path() {
        let mut g = chain(3);
        g.try_rebuild_closure().unwrap();
        assert!(g.closure_valid);
        assert_eq!(g.desc.get(&1).unwrap(), &HashSet::from([2, 3]));

        // P0 MR 2 (inverted): a new node now INVALIDATES the closure...
        g.add_node(Node::new(4, "n4"));
        assert!(
            !g.closure_valid,
            "add_node invalidates the closure (P0 MR 2)"
        );
        // ...so the next link does NOT update it incrementally; queries fall
        // back to BFS and stay correct.
        g.link(3, 4).unwrap();
        assert!(!g.closure_valid);
        assert!(g.reaches(1, 4));
        // An explicit rebuild restores the incremental path...
        g.try_rebuild_closure().unwrap();
        assert!(g.closure_valid);
        assert_eq!(g.desc.get(&1).unwrap(), &HashSet::from([2, 3, 4]));
        assert_eq!(g.anc.get(&4).unwrap(), &HashSet::from([1, 2, 3]));
        // ...and a link on a fresh closure updates it incrementally again.
        g.add_node(Node::new(5, "n5"));
        g.try_rebuild_closure().unwrap();
        g.link(4, 5).unwrap();
        assert!(g.closure_valid);
        assert_eq!(g.desc.get(&1).unwrap(), &HashSet::from([2, 3, 4, 5]));
    }

    #[cfg(feature = "unchecked")]
    #[test]
    fn unchecked_link_marks_closure_stale_even_when_fresh() {
        let mut g = chain(3);
        g.try_rebuild_closure().unwrap();
        assert!(g.closure_valid);
        // P0 MR 2: add_node already invalidated the closure...
        g.add_node(Node::new(4, "n4"));
        assert!(!g.closure_valid);
        g.link(3, 4).unwrap();
        assert!(
            !g.closure_valid,
            "unchecked links always mark the closure stale"
        );
        // BFS fallback still answers correctly.
        assert!(g.reaches(1, 4));
    }

    #[test]
    fn unlink_marks_closure_stale_without_rebuilding() {
        let mut g = chain(3);
        g.try_rebuild_closure().unwrap();
        assert!(g.closure_valid);

        g.unlink(1, 2).unwrap();
        assert!(!g.closure_valid);
        // The maps are NOT rebuilt: they still hold pre-unlink reachability.
        assert!(g.desc.get(&1).unwrap().contains(&3), "stale map kept as-is");
        // Queries fall back to BFS and stay correct.
        assert!(!g.reaches(1, 3));
        assert!(g.reaches(2, 3));
    }

    #[test]
    fn remove_node_marks_closure_stale_without_rebuilding() {
        let mut g = chain(3);
        g.try_rebuild_closure().unwrap();

        g.remove_node(2).unwrap();
        assert!(!g.closure_valid);
        // desc[1] still lists the removed node 2: the maps are stale.
        assert!(g.desc.get(&1).unwrap().contains(&2));
        // BFS fallback: 1 no longer reaches anything.
        assert!(!g.reaches(1, 2));
        assert!(!g.reaches(1, 3));
    }

    #[test]
    fn compact_ids_marks_closure_stale() {
        let mut g: Graph = Graph::new();
        for id in [10, 20, 30] {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(10, 20).unwrap();
        g.link(20, 30).unwrap();
        g.try_rebuild_closure().unwrap();
        assert!(g.closure_valid);

        let map = g.compact_ids();
        assert!(!g.closure_valid);
        assert_eq!(map.get(&10), Some(&0));
        // BFS fallback on the renumbered graph.
        assert!(g.reaches(0, 2));
        assert!(g.is_ancestor(0, 2));
    }

    #[test]
    fn reaches_trusts_the_maps_when_closure_is_marked_fresh() {
        // Trust boundary: closure_valid = true means the maps are
        // authoritative, even when they are wrong (hand-crafted here).
        // P0 MR 2 note: the public API can no longer produce this state —
        // `try_rebuild_closure` validates first and every mutator
        // (`add_node`, `get_mut`, `unlink`, `remove_node`, `compact_ids`)
        // invalidates — so this remains an in-crate defense characterization
        // of `reaches()`'s contract only.
        let mut nodes = HashMap::new();
        nodes.insert(1, Node::new(1, "n1"));
        nodes.insert(2, Node::new(2, "n2"));
        // Real link 1 -> 2 exists in the adjacency (chantier A2: in `adj`)...
        let adj = HashMap::from([
            (
                1,
                Adj {
                    parents: vec![],
                    children: vec![2],
                },
            ),
            (
                2,
                Adj {
                    parents: vec![1],
                    children: vec![],
                },
            ),
        ]);
        let g: Graph = Graph {
            nodes,
            adj,
            weights: HashMap::new(),
            // ...but the closure maps claim the opposite.
            desc: HashMap::from([(1, HashSet::from([99])), (2, HashSet::new())]),
            anc: HashMap::from([(1, HashSet::new()), (2, HashSet::from([99]))]),
            closure_valid: true,
            _constraints: PhantomData,
        };
        assert!(g.reaches(1, 99), "marked-fresh maps are trusted");
        assert!(
            !g.reaches(1, 2),
            "real link ignored: the maps are authoritative"
        );
    }

    #[test]
    fn deserialized_graph_has_dormant_closure_and_bfs_fallback() {
        // Serde v2 (chantier A2, note 126): nodes map (payloads only) +
        // explicit link records with weights. Roundtrip through JSON now
        // works — the old format's tuple-keyed weight map was rejected by
        // serde_json ("key must be a string").
        let g = chain(3);
        let json = serde_json::to_string(&g).unwrap();
        let mut h: Graph = serde_json::from_str(&json).unwrap();

        // The closure fields are not serialized: the flag comes back false
        // (dormant). The maps carry only the empty per-node entries that
        // `add_node` inserts during the validated rebuild — exactly the state
        // of the same graph built through the public API (see the state_eq
        // assertion below): no reachability data is exposed.
        assert!(!h.closure_valid);
        assert_eq!(h.desc.len(), g.desc.len());
        assert!(h.desc.values().all(|s| s.is_empty()));
        assert_eq!(h.anc.len(), g.anc.len());
        assert!(h.anc.values().all(|s| s.is_empty()));
        // Adjacency is rebuilt by the validated path; parents are derived from
        // the children.
        assert_eq!(h.children(1), &[2]);
        assert_eq!(h.parents(2), &[1]);
        assert_eq!(h, g);
        assert!(
            h.state_eq(&g),
            "full-state roundtrip: closure maps and flag included"
        );
        // Queries still answer correctly via the BFS fallback...
        assert!(h.reaches(1, 3));
        assert!(h.is_ancestor(1, 2));
        // ...and the fail-closed rebuild now SUCCEEDS (links carry weights).
        h.try_rebuild_closure().unwrap();
        assert!(h.closure_valid);
        // On a COHERENT graph (public API), the rebuild restores the O(1) path.
        let mut k = chain(3);
        k.try_rebuild_closure().unwrap();
        assert!(k.closure_valid);
        assert_eq!(k.desc.get(&1).unwrap(), &HashSet::from([2, 3]));
        assert!(k.reaches(1, 3));
    }

    #[test]
    fn serde_v2_deserialize_is_fail_closed() {
        // Structural refusals — enforced even under the `unchecked` feature
        // (node existence and payload/id consistency are always checked).
        // Link to an unknown id -> refused.
        let bad = r#"{"nodes":{"1":{"id":1,"name":"n1","alias":null,"created":0,"completed":null}},"links":[{"origin":1,"dest":99,"weight":null}]}"#;
        assert!(serde_json::from_str::<Graph>(bad).is_err());
        // Payload id != map key -> refused.
        let bad = r#"{"nodes":{"1":{"id":2,"name":"n1","alias":null,"created":0,"completed":null}},"links":[]}"#;
        assert!(serde_json::from_str::<Graph>(bad).is_err());
        // Diamond under Dag -> accepted (Dag allows diamonds; under
        // `unchecked` the constraint checks are skipped anyway).
        let ok = r#"{"nodes":{"1":{"id":1,"name":"n1","alias":null,"created":0,"completed":null},"2":{"id":2,"name":"n2","alias":null,"created":0,"completed":null},"3":{"id":3,"name":"n3","alias":null,"created":0,"completed":null},"4":{"id":4,"name":"n4","alias":null,"created":0,"completed":null}},"links":[{"origin":1,"dest":2,"weight":null},{"origin":1,"dest":3,"weight":null},{"origin":2,"dest":4,"weight":null},{"origin":3,"dest":4,"weight":null}]}"#;
        let g: Graph<crate::constraints::Dag> = serde_json::from_str(ok).unwrap();
        assert_eq!(g.parents(4), &[2, 3]);
    }

    /// Constraint refusals at import — only meaningful without the
    /// `unchecked` feature, which skips `Constraints::check_link`
    /// (cycle/diamond) by design.
    #[cfg(not(feature = "unchecked"))]
    #[test]
    fn serde_v2_deserialize_refuses_constraint_violations() {
        // Cycle under Multitree -> refused.
        let bad = r#"{"nodes":{"1":{"id":1,"name":"n1","alias":null,"created":0,"completed":null},"2":{"id":2,"name":"n2","alias":null,"created":0,"completed":null}},"links":[{"origin":1,"dest":2,"weight":null},{"origin":2,"dest":1,"weight":null}]}"#;
        assert!(serde_json::from_str::<Graph>(bad).is_err());
        // Diamond under Multitree -> refused.
        let bad = r#"{"nodes":{"1":{"id":1,"name":"n1","alias":null,"created":0,"completed":null},"2":{"id":2,"name":"n2","alias":null,"created":0,"completed":null},"3":{"id":3,"name":"n3","alias":null,"created":0,"completed":null},"4":{"id":4,"name":"n4","alias":null,"created":0,"completed":null}},"links":[{"origin":1,"dest":2,"weight":null},{"origin":1,"dest":3,"weight":null},{"origin":2,"dest":4,"weight":null},{"origin":3,"dest":4,"weight":null}]}"#;
        assert!(serde_json::from_str::<Graph>(bad).is_err());
    }

    #[test]
    fn serde_v2_output_is_deterministic_and_link_sorted() {
        // Dag (not Multitree): the fixture 1 -> {2, 3}, 2 -> 3 is a diamond,
        // which Multitree refuses by construction.
        let build = || {
            let mut g: Graph<crate::constraints::Dag> = Graph::new();
            for id in 1..=3 {
                g.add_node(Node::new(id, format!("n{id}")));
            }
            g.link(2, 3).unwrap();
            g.link(1, 3).unwrap();
            g.link(1, 2).unwrap();
            g
        };
        let json = serde_json::to_string(&build()).unwrap();
        // Deterministic output (note 126 #5): two independently built,
        // identical graphs serialize to the exact same string (nodes sorted
        // by id, links sorted by (origin, dest)).
        assert_eq!(json, serde_json::to_string(&build()).unwrap());
        // links sorted by (origin, dest): 1->2, 1->3, 2->3
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        let origins: Vec<i64> = v["links"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| (l["origin"].as_i64().unwrap(), l["dest"].as_i64().unwrap()))
            .map(|(o, d)| o * 10 + d)
            .collect();
        assert_eq!(origins, vec![12, 13, 23]);
        // no adjacency keys in the node payloads
        assert!(v["nodes"]["1"].get("children").is_none());
        assert!(v["nodes"]["1"].get("parents").is_none());
    }

    #[test]
    fn add_node_silently_replaces_an_existing_id() {
        let mut g = chain(2); // 1 -> 2
        g.add_node(Node::new(1, "replaced"));

        // The payload is replaced...
        assert_eq!(g.get(1).unwrap().name, "replaced");
        // ...and the adjacency of the old node is lost: 1 no longer lists
        // child 2, while 2 still lists parent 1 (asymmetric, incoherent).
        assert!(!g.has_child(1, 2));
        assert!(g.parents(2).contains(&1));
    }

    #[test]
    fn add_node_invalidates_a_fresh_closure() {
        // P0 MR 2 (inverted characterization): add_node marks the closure
        // stale BEFORE inserting — for a fresh id as for a replacement.
        let mut g = chain(2);
        g.try_rebuild_closure().unwrap();
        assert!(g.closure_valid);
        assert_eq!(g.desc.get(&1).unwrap(), &HashSet::from([2]));

        // Fresh id: invalidated too (conservative, uniform rule).
        g.add_node(Node::new(3, "n3"));
        assert!(!g.closure_valid, "add_node invalidates even for a fresh id");
        // BFS fallback stays correct.
        assert!(g.reaches(1, 2));
        assert!(!g.reaches(1, 3));

        // Replacement: invalidated as well; the stale maps are no longer
        // authoritative (old code kept the flag fresh with desynchronized
        // maps — see the P0 probe in tests/p0_closure_integrity.rs).
        g.try_rebuild_closure().unwrap();
        g.add_node(Node::new(1, "replaced"));
        assert!(!g.closure_valid, "add_node replace invalidates the closure");
        assert!(
            !g.reaches(1, 2),
            "BFS fallback: the replaced node 1 lists no children"
        );
    }

    #[test]
    #[allow(deprecated)] // épingle volontairement la sémantique de get_mut (A3-3)
    fn get_mut_invalidates_the_closure_conservatively() {
        // P0 MR 2 (inverted characterization): get_mut marks the closure
        // stale BEFORE returning &mut N — even for a payload-only mutation.
        let mut g = chain(2); // 1 -> 2
        g.try_rebuild_closure().unwrap();
        assert!(g.closure_valid);

        // Payload-only mutation: invalidated all the same (conservative rule;
        // a dedicated payload API can optimize this in P1).
        g.get_mut(1).unwrap().name = "renamed".to_string();
        assert!(
            !g.closure_valid,
            "payload-only get_mut invalidates (P0 MR 2)"
        );

        // Structural hand-edit through get_mut: creates the cycle 1 <-> 2,
        // bypassing link validation entirely. The closure is stale, so
        // queries fall back to BFS and answer CORRECTLY (old code trusted
        // the stale maps and answered wrongly — the note-105 defect).
        g.try_rebuild_closure().unwrap(); // fresh again on the coherent graph
        assert!(g.closure_valid);
        g.adj_mut_raw(2).unwrap().children.push(1);
        g.adj_mut_raw(1).unwrap().parents.push(2);
        assert!(!g.closure_valid);
        assert!(g.reaches(2, 1), "BFS fallback sees the hand-edited link");
        // Structural audits still detect the incoherence.
        assert!(g.has_back_edge());
        assert!(!g.check_invariants().is_empty());
    }

    #[test]
    fn try_rebuild_closure_is_fail_closed_on_an_incoherent_graph() {
        // P0 MR 2: an invalid graph never gets a fresh closure — the error is
        // returned, the flag stays false and no partial maps are exposed.
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "n1"));
        g.add_node(Node::new(2, "n2"));
        // Incoherent (P0 MR 1): symmetric link without a weight entry,
        // built through the get_mut bypass.
        g.adj_mut_raw(1).unwrap().children.push(2);
        g.adj_mut_raw(2).unwrap().parents.push(1);
        assert!(g.validate_global().is_err());

        let err = g.try_rebuild_closure().unwrap_err();
        assert!(matches!(
            err,
            ValidationError::MissingWeight { from: 1, to: 2 }
        ));
        assert!(!g.closure_valid, "flag stays false on failure");
        assert!(
            g.desc.values().all(|s| s.is_empty()) && g.anc.values().all(|s| s.is_empty()),
            "no reachability data exposed (only the empty per-node entries add_node inserts)"
        );
        // BFS fallback still answers correctly.
        assert!(g.reaches(1, 2));

        // After repairing the graph (real validated link), the rebuild
        // succeeds and restores the incremental path.
        g.adj_mut_raw(1).unwrap().children.retain(|&c| c != 2);
        g.adj_mut_raw(2).unwrap().parents.retain(|&p| p != 1);
        g.link(1, 2).unwrap();
        g.try_rebuild_closure().unwrap();
        assert!(g.closure_valid);
        assert_eq!(g.desc.get(&1).unwrap(), &HashSet::from([2]));
    }

    // ── Moved from tests/p0_closure_integrity.rs (chantier A2, arbitrage #5):
    // the hand-edited adjacency fixtures need the crate-internal raw bypass
    // `adj_mut_raw`. Link-behavior probes are gated on `not(unchecked)`.

    /// Defect (note 105): fresh closure + raw-adjacency bypass adding 2 -> 3
    /// without invalidation → link(3, 1) ACCEPTED the cycle 1->2->3->1 in
    /// Graph<Dag> (the stale maps claimed 1 does not reach 3).
    /// Fixture: nodes 1, 2, 3 with initial link 1 -> 2, fresh closure, then
    /// 2 -> 3 added via the raw bypass, then link(3, 1).
    #[cfg(not(feature = "unchecked"))]
    #[test]
    fn stale_closure_after_raw_edit_no_longer_accepts_a_cycle() {
        let mut g: Graph<Dag> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.try_rebuild_closure().unwrap(); // fresh closure
        // Bypass: add 2 -> 3 through the raw adjacency path — invalidates
        // the closure.
        g.adj_mut_raw(2).unwrap().children.push(3);
        g.adj_mut_raw(3).unwrap().parents.push(2);
        // link(3, 1) closes the cycle 1 -> 2 -> 3 -> 1: REFUSED with the exact
        // variant, and the graph is left unchanged (validation runs first).
        assert_eq!(g.link(3, 1), Err(LinkError::Cycle));
        assert!(
            !g.has_child(3, 1),
            "refused link leaves the graph unchanged"
        );
        // The hand-edited graph is incoherent (asymmetric 2->3), but no cycle
        // was introduced by the refused link.
        assert!(!g.has_back_edge());
    }

    /// Plan MR 2 §1: get_mut invalidates conservatively BEFORE returning
    /// &mut N, even for a payload-only mutation. The flag itself is asserted
    /// in `get_mut_invalidates_the_closure_conservatively`; here the
    /// behavioral consequence.
    #[cfg(not(feature = "unchecked"))]
    #[test]
    #[allow(deprecated)] // épingle volontairement la sémantique de get_mut (A3-3)
    fn get_mut_payload_only_mutation_also_invalidates() {
        let mut g: Graph<Dag> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.try_rebuild_closure().unwrap();
        g.get_mut(1).unwrap().name = "renamed".to_string(); // payload-only
        g.adj_mut_raw(2).unwrap().children.push(3);
        g.adj_mut_raw(3).unwrap().parents.push(2);
        assert_eq!(
            g.link(3, 1),
            Err(LinkError::Cycle),
            "cycle must be refused even after a payload-only get_mut"
        );
    }

    /// A3-3 (arbitrage note 126 #3) : update_payload applique la mutation
    /// payload et préserve la closure incrémentale (contrast with get_mut).
    #[test]
    fn update_payload_applies_and_preserves_the_closure() {
        let mut g: Graph = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();
        g.try_rebuild_closure().unwrap();
        assert!(g.closure_fresh());

        g.update_payload(2, |n| n.name = "renamed".to_string())
            .expect("nœud 2 présent");
        assert_eq!(g.get(2).unwrap().name, "renamed");
        // Structure inchangée → la closure reste authoritative (contrast
        // get_mut qui la marque stale conservativement).
        assert!(
            g.closure_fresh(),
            "update_payload doit préserver la closure (arbitrage A3 #3)"
        );
        assert!(g.reaches(1, 3), "requête closure toujours O(1)");
    }

    /// A3-3 : update_payload est fail-closed sur id inconnu (never panics).
    #[test]
    fn update_payload_unknown_id_is_refused_fail_closed() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "n1"));
        assert_eq!(
            g.update_payload(99, |n| n.name = "x".to_string()),
            Err(LinkError::NodeNotFound(99))
        );
        assert_eq!(g.get(1).unwrap().name, "n1", "rien n'a changé");
    }

    /// A3-3 : documenté — si label_hash change, canonical_hash change (la
    /// closure structurelle, elle, est préservée).
    #[test]
    fn update_payload_label_change_updates_canonical_hash_but_not_closure() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "a"));
        g.add_node(Node::new(2, "b"));
        g.link(1, 2).unwrap();
        g.try_rebuild_closure().unwrap();
        let before = g.canonical_hash();
        g.update_payload(1, |n| n.name = "z".to_string())
            .expect("nœud 1 présent");
        assert_ne!(
            g.canonical_hash(),
            before,
            "label_hash entre dans canonical_hash (contrat documenté)"
        );
        assert!(g.closure_fresh(), "closure structurelle préservée");
    }

    /// P0 MR 2 exit criterion: on an invalid graph the error is returned and
    /// no fresh (or partial) closure state is exposed. Feature-independent
    /// (validate_global checks weights under `unchecked` too), so the `Dag`
    /// type is fully qualified: the module's `Dag` import is gated
    /// `not(unchecked)`.
    #[test]
    fn try_rebuild_closure_refuses_an_incoherent_graph_fail_closed() {
        let mut g: Graph<crate::constraints::Dag> = Graph::new();
        g.add_node(Node::new(1, "n1"));
        g.add_node(Node::new(2, "n2"));
        // Incoherent (P0 MR 1): symmetric link without a weight entry.
        g.adj_mut_raw(1).unwrap().children.push(2);
        g.adj_mut_raw(2).unwrap().parents.push(1);
        assert_eq!(
            g.try_rebuild_closure(),
            Err(ValidationError::MissingWeight { from: 1, to: 2 })
        );
        // BFS fallback still answers correctly after the refusal.
        assert!(g.is_ancestor(1, 2));
        // After repairing the graph, the rebuild succeeds (idempotent).
        g.adj_mut_raw(1).unwrap().children.retain(|&c| c != 2);
        g.adj_mut_raw(2).unwrap().parents.retain(|&p| p != 1);
        g.link(1, 2).unwrap();
        g.try_rebuild_closure().unwrap();
        g.try_rebuild_closure().unwrap();
        assert!(g.is_ancestor(1, 2));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod try_compact_ids_tests {
    //! Unit tests for `try_compact_ids` (phase 3): the orphan-weight case is
    //! not constructible through the public API (weights are private and
    //! JSON cannot carry tuple keys), hence struct literals here, like the
    //! hardening tests.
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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod p1_fallible_variant_tests {
    //! Crate-internal probes for the P1 MR 3 fail-closed variants
    //! (`try_filter` / `try_transitive_reduction`): fixtures that the public
    //! API cannot build (weighted incoherent graphs via `apply_link_raw`,
    //! private weight table) — the integration probes in
    //! `tests/p1_fallible_variants.rs` cover the public-bypass cases.
    use super::*;
    use crate::constraints::Dag;
    #[cfg(not(feature = "unchecked"))]
    use crate::constraints::Multitree;

    /// Weighted cycle 1 -> 2 -> 1 built crate-internally: the fail-closed
    /// re-application must propagate `Cycle` (deterministic witness: ids
    /// sorted, 1 re-applied before 2) where the infallible `filter`
    /// silently ignores the rejected re-application.
    #[cfg(not(feature = "unchecked"))]
    #[test]
    fn try_filter_propagates_cycle_on_incoherent_source() {
        let mut g: Graph<Multitree, Node, i32> = Graph::new();
        for id in 1..=2 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.apply_link_raw(1, 2, 42);
        g.apply_link_raw(2, 1, 7); // weighted backlink: closes the cycle
        match g.try_filter(|_| true) {
            Err(LinkError::Cycle) => {}
            other => panic!("expected Cycle, got {other:?}"),
        }
        // the infallible version does not panic but drops the refused link
        // (which one survives depends on HashMap iteration order)
        let out = g.filter(|_| true);
        assert_ne!(
            out.has_child(1, 2),
            out.has_child(2, 1),
            "exactly one of the two cycle links survives the infallible filter"
        );
    }

    /// Dangling child 1 -> 99 with a weight entry (crate-internal fixture):
    /// `try_transitive_reduction` propagates `NodeNotFound(99)` where the
    /// infallible version ignores the rejected re-application.
    #[test]
    fn try_transitive_reduction_propagates_node_not_found_on_dangling_child() {
        let mut g: Graph<Dag, Node, i32> = Graph::new();
        for id in 1..=2 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.apply_link_raw(1, 2, 42);
        // dangling adjacency 1 -> 99 with a weight entry (99 does not exist)
        if let Some(o) = g.adj_mut_raw(1) {
            o.children.push(99);
        }
        g.weights.insert((1, 99), 5);
        match g.try_transitive_reduction() {
            Err(LinkError::NodeNotFound(99)) => {}
            other => panic!("expected NodeNotFound(99), got {other:?}"),
        }
    }

    /// Determinism of the error witness: the same incoherent input yields
    /// the same first error across repeated runs (sorted re-application).
    #[test]
    fn try_filter_error_witness_is_deterministic() {
        let mut g: Graph<Dag, Node, i32> = Graph::new();
        for id in 1..=4 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.apply_link_raw(1, 2, 42);
        // two weightless links: 1 -> 3 and 1 -> 4 (children sorted: 3 < 4)
        if let Some(o) = g.adj_mut_raw(1) {
            o.children.push(4);
            o.children.push(3);
        }
        for _ in 0..8 {
            match g.try_filter(|_| true) {
                Err(LinkError::MissingWeight {
                    origin,
                    destination,
                }) => assert_eq!((origin, destination), (1, 3)),
                other => {
                    panic!("expected MissingWeight {{ origin: 1, destination: 3 }}, got {other:?}")
                }
            }
        }
    }

    // ── Moved from tests/p1_fallible_variants.rs (chantier A2, arbitrage #5):
    // incoherent fixtures (weightless link) need the crate-internal raw
    // adjacency bypass `adj_mut_raw`. The MissingWeight probes are
    // feature-independent: the weight lookup lives in the try_ variants
    // themselves, not behind a cfg gate.

    /// Incoherent graph: nodes 1..=3, valid link 1 -> 2 (w 42), plus a
    /// weightless link 1 -> 3 (adjacency without weight entry and without
    /// backlink).
    fn weightless_link_graph() -> Graph<Dag, Node, i32> {
        let mut g: Graph<Dag, Node, i32> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link_weighted(1, 2, 42).unwrap();
        g.adj_mut_raw(1).unwrap().children.push(3);
        g
    }

    #[test]
    fn try_filter_refuses_weightless_link_with_exact_witness() {
        let g = weightless_link_graph();
        match g.try_filter(|_| true) {
            Err(LinkError::MissingWeight {
                origin,
                destination,
            }) => {
                assert_eq!((origin, destination), (1, 3));
            }
            other => {
                panic!("expected MissingWeight {{ origin: 1, destination: 3 }}, got {other:?}")
            }
        }
    }

    #[test]
    fn try_filter_predicate_can_exclude_the_incoherent_link() {
        // keeping only nodes 1 and 2 drops the weightless 1 -> 3 link: Ok
        let g = weightless_link_graph();
        let out = g
            .try_filter(|n| n.id <= 2)
            .expect("incoherent link excluded by the predicate");
        assert!(out.has_child(1, 2));
        assert!(!out.has_child(1, 3));
        assert_eq!(out.edge_weight(1, 2), Some(&42));
    }

    #[test]
    fn try_transitive_reduction_refuses_weightless_link() {
        let g = weightless_link_graph();
        // 1 -> 3 is not redundant (no other child of 1 reaches 3), so the
        // weight check fires with a deterministic witness
        match g.try_transitive_reduction() {
            Err(LinkError::MissingWeight {
                origin,
                destination,
            }) => {
                assert_eq!((origin, destination), (1, 3));
            }
            other => {
                panic!("expected MissingWeight {{ origin: 1, destination: 3 }}, got {other:?}")
            }
        }
    }

    // Axe 1 anti-dérive (note vault 124) : côté infaillible des paires
    // filter/TR — the same incoherent input, two deliberately distinct
    // contracts.

    #[test]
    fn filter_defaults_weight_on_weightless_kept_link() {
        // Pins the infallible side of the deliberately distinct contract
        // (P1 debt, note 106): the infallible variant defaults, the
        // fail-closed variant refuses.
        let g = weightless_link_graph();
        let out = g.filter(|_| true);
        assert!(
            out.has_child(1, 3),
            "weightless link is KEPT infallible-side"
        );
        assert_eq!(
            out.edge_weight(1, 3),
            Some(&0),
            "weight defaulted to i32::default()"
        );
        assert_eq!(
            out.edge_weight(1, 2),
            Some(&42),
            "valid link keeps its weight"
        );
    }

    #[test]
    fn transitive_reduction_defaults_weight_on_weightless_kept_edge() {
        // 1 -> 3 is not redundant on this fixture: no other child of 1
        // reaches 3, so the edge is kept with the defaulted weight 0.
        let g = weightless_link_graph();
        let out = g.transitive_reduction();
        assert!(out.has_child(1, 3), "non-redundant weightless edge is KEPT");
        assert_eq!(
            out.edge_weight(1, 3),
            Some(&0),
            "weight defaulted to i32::default()"
        );
        assert_eq!(
            out.edge_weight(1, 2),
            Some(&42),
            "valid edge keeps its weight"
        );
    }

    #[test]
    fn infallible_defaults_vs_fallible_refuses_same_input() {
        // Same incoherent input, two deliberately different contracts: this
        // test fails if a future refactor unifies the behaviours.
        let g = weightless_link_graph();
        let infallible = g.filter(|_| true);
        assert_eq!(infallible.edge_weight(1, 3), Some(&0));
        match g.try_filter(|_| true) {
            Err(LinkError::MissingWeight {
                origin,
                destination,
            }) => {
                assert_eq!((origin, destination), (1, 3));
            }
            other => {
                panic!("expected MissingWeight {{ origin: 1, destination: 3 }}, got {other:?}")
            }
        }
    }

    /// Mirror of `try_filter_error_witness_is_deterministic` for
    /// `try_transitive_reduction`: two weightless links 1 -> 4 and 1 -> 3
    /// injected through the raw adjacency bypass in REVERSE sorted order
    /// (children unsorted: [2, 4, 3]). On this fixture both weightless edges
    /// are non-redundant (no other child of 1 reaches 3 nor 4), so they are
    /// kept, and the weight check fires on the first one in the internally
    /// sorted id/children order — the witness must be (1, 3) on every
    /// repetition, regardless of insertion order.
    #[test]
    fn try_transitive_reduction_first_witness_deterministic() {
        let mut g: Graph<Dag, Node, i32> = Graph::new();
        for id in 1..=4 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link_weighted(1, 2, 42).unwrap(); // valid weighted link
        // two weightless links via the raw adjacency bypass, in reverse
        // sorted order
        g.adj_mut_raw(1).unwrap().children.push(4);
        g.adj_mut_raw(1).unwrap().children.push(3); // children unsorted: [2, 4, 3]
        for _ in 0..8 {
            match g.try_transitive_reduction() {
                Err(LinkError::MissingWeight {
                    origin,
                    destination,
                }) => assert_eq!((origin, destination), (1, 3)),
                other => {
                    panic!("expected MissingWeight {{ origin: 1, destination: 3 }}, got {other:?}")
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod payload_node_tests {
    use super::*;
    use crate::constraints::Dag;
    use std::collections::hash_map::DefaultHasher;
    use std::hash::Hasher;

    #[test]
    fn new_and_payload_accessors() {
        let mut n = PayloadNode::new(7, String::from("hello"));
        assert_eq!(n.id, 7);
        assert_eq!(n.payload(), "hello");
        // Chantier A2 (note 126): a payload carries no adjacency — root/leaf
        // are graph-level notions now, read with `Graph::parents` /
        // `Graph::children` (see `adjacency_lists_live_in_the_graph_not_the_payload`).
        let mut g: Graph<Dag, PayloadNode<String>> = Graph::new();
        g.add_node(PayloadNode::new(7, String::from("hello")));
        assert!(g.parents(7).is_empty()); // root
        assert!(g.children(7).is_empty()); // leaf

        n.payload_mut().push('!');
        assert_eq!(n.payload(), "hello!");
        // `Deref`/`DerefMut` reach the payload directly
        assert_eq!(n.len(), 6);
        n.push('?');
        assert_eq!(&*n, "hello!?");

        assert_eq!(n.into_payload(), "hello!?");
    }

    #[test]
    fn adjacency_lists_live_in_the_graph_not_the_payload() {
        // Chantier A2 (note 126): the historical `NodeData` mutators
        // (`add_parent`/`add_child`/`remove_*`/`clear_links`) are gone from
        // the payload; the same push/retain/clear semantics now apply to the
        // graph's `adj` entries, through the documented raw bypass
        // `adj_mut_raw` (test builds only).
        let mut g: Graph<Dag, PayloadNode<u32, u32>, (), u32> = Graph::new();
        g.add_node(PayloadNode::new(1, 10u32));
        let a = g.adj_mut_raw(1).unwrap();
        a.parents.push(2);
        a.parents.push(3);
        a.children.push(4);
        a.children.push(4);
        assert_eq!(g.parents(1), &[2, 3]);
        assert_eq!(g.children(1), &[4, 4]);
        assert!(!g.parents(1).is_empty());
        assert!(!g.children(1).is_empty());

        // `remove_*` semantics = `retain`: every matching id is removed.
        let a = g.adj_mut_raw(1).unwrap();
        a.parents.retain(|&p| p != 2);
        a.children.retain(|&c| c != 4);
        assert_eq!(g.parents(1), &[3]);
        assert!(g.children(1).is_empty());

        g.adj_mut_raw(1).unwrap().children.push(5);
        g.adj_mut_raw(1).unwrap().parents.clear();
        g.adj_mut_raw(1).unwrap().children.clear();
        assert!(g.parents(1).is_empty());
        assert!(g.children(1).is_empty());

        // `set_id` (the `compact_ids` renumbering hook) still rewrites the
        // payload id — checked on a standalone payload, as before chantier A2.
        let mut n: PayloadNode<u32, u32> = PayloadNode::new(1, 10u32);
        n.set_id(9);
        assert_eq!(n.id(), 9);
        assert_eq!(n.id, 9);
    }

    #[test]
    fn date_node_and_label_hash_keep_documented_defaults() {
        let a: PayloadNode<u8> = PayloadNode::new(1, 1u8);
        let b: PayloadNode<u8> = PayloadNode::new(1, 2u8);
        // a generic payload is never a date node
        assert!(!a.is_date_node());
        // structure-only hashing: the payload does not participate, so two
        // nodes with the same id but different payloads hash identically
        let hash_of = |n: &PayloadNode<u8>| {
            let mut h = DefaultHasher::new();
            n.label_hash(&mut h);
            h.finish()
        };
        assert_eq!(hash_of(&a), hash_of(&b));
    }

    #[test]
    fn graph_drives_adjacency_through_link_unlink() {
        let mut g: Graph<Multitree, PayloadNode<String>> = Graph::new();
        g.add_node(PayloadNode::new(1, "root".to_string()));
        g.add_node(PayloadNode::new(2, "a".to_string()));
        g.add_node(PayloadNode::new(3, "b".to_string()));
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();

        assert_eq!(g.children(1), &[2, 3]);
        assert!(!g.children(1).is_empty()); // not a leaf
        assert_eq!(g.parents(2), &[1]);
        assert!(!g.parents(2).is_empty()); // not a root

        g.unlink(1, 3).unwrap();
        assert_eq!(g.parents(3), &[] as &[i64]);
        assert_eq!(g.children(1), &[2]);
        assert!(g.parents(3).is_empty()); // root again
    }

    #[cfg(not(feature = "unchecked"))]
    #[test]
    fn multitree_still_rejects_diamonds_with_payload_node() {
        let mut g: Graph<Multitree, PayloadNode<String>> = Graph::new();
        for id in 1..=3 {
            g.add_node(PayloadNode::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        // 2 -> 3 would give two paths from 1 to 3: diamond, rejected
        assert!(matches!(g.link(2, 3), Err(LinkError::Diamond)));
        assert_eq!(g.parents(3), &[1]);
    }

    #[test]
    fn compact_ids_renumbers_through_set_id() {
        let mut g: Graph<Dag, PayloadNode<u32>, ()> = Graph::new();
        g.add_node(PayloadNode::new(10, 100u32));
        g.add_node(PayloadNode::new(20, 200u32));
        g.link(10, 20).unwrap();

        let map = g.compact_ids();
        assert_eq!(map[&10], 0);
        assert_eq!(map[&20], 1);
        assert_eq!(g.get(0).unwrap().id, 0);
        assert_eq!(g.get(0).unwrap().payload(), &100);
        assert_eq!(g.parents(1), &[0]);
        assert_eq!(g.children(0), &[1]);
    }
}

// Gated `not(unchecked)` (pattern maison, ex. modules de tests de
// validation aux alentours) : le domaine de contrat sondé suppose la
// construction **validée** — `random_multitree` est sans diamant par
// construction parce que chaque arête passe par `check_link`, et
// `link(3, 1)` refuse le cycle — or sous la feature `unchecked`,
// `link_weighted` saute justement `check_link` (CI `--all-features` :
// précondition « diamant présent » et fixture (d) en échec, corrigé
// 2026-12-29). La sonde tourne en config défaut et features cochées.
// (Commentaire simple `//` et non `///` : le module porte déjà des docs
// internes `//!`, un doc externe déclencherait clippy::mixed_attributes_style.)
#[cfg(all(test, not(feature = "unchecked")))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod lot_diamond_agree_tests {
    //! Anti-dérive (finding 2026-12-29, note vault 125) : épingle l'ACCORD
    //! entre les deux détecteurs de diamants délibérément distincts de
    //! mirt-core — `Graph::link_creates_diamond` (par lien : intersection
    //! `anc(u)∪{u}` × `desc(v)∪{v}`, utilisé par `Multitree::check_link`
    //! pour refuser une arête qui fermerait un diamant) et
    //! `Graph::find_diamond` (global : DFS 3 couleurs ancré sur les
    //! racines, utilisé par `check_global` / `check_invariants`). Une
    //! correction appliquée à l'un sans l'autre (dérive) n'est détectée
    //! nulle part ailleurs : ces tests échouent dans ce cas.
    //!
    //! Domaine de contrat commun : `check_link` (src/constraints.rs) teste
    //! le cycle (`reaches(dest, origin)`) AVANT le diamant — on ne sonde
    //! donc que des ajouts **acycliques** (`!g.reaches(v, u)`) sur des
    //! graphes **sans diamant** (précondition assertée). Sous ces deux
    //! préconditions, les deux détecteurs doivent rendre le même verdict
    //! pour chaque paire candidate `(u, v)` : l'ajout `u -> v` crée un
    //! diamant si et seulement si le détecteur global en trouve un sur le
    //! graphe augmenté.

    use super::*;
    use crate::random::random_multitree;

    /// Ajoute l'arête `u -> v` par bypass interne (même mécanique que les
    /// fixtures existantes : `adj_mut_raw`, l'équivalent chantier A2 de
    /// l'ancien `get_mut` + mutators `add_child`/`add_parent`), sans passer
    /// par la validation de `link`.
    fn bypass_link<Ix: IndexType>(g: &mut Graph<Multitree, Node<Ix>, (), Ix>, u: Ix, v: Ix) {
        g.adj_mut_raw(u).unwrap().children.push(v);
        g.adj_mut_raw(v).unwrap().parents.push(u);
    }

    /// Sonde une paire de graphes : énumère les paires ordonnées candidates
    /// (u != v, pas d'arête déjà présente, ajout **acyclique** — domaine de
    /// contrat de `check_link`, qui check le cycle AVANT le diamant), puis
    /// pour chaque paire (échantillonnée au pas `stride` pour n >= 32) :
    /// `link_creates_diamond(u, v)` doit prédire exactement ce que
    /// `find_diamond()` observe sur le graphe augmenté de l'arête u -> v
    /// (ajoutée par bypass). Retourne le nombre de paires sondées.
    ///
    /// Précondition fail-closed assertée : le graphe doit être **sans
    /// diamant** (sinon la sonde ne prouverait rien).
    fn probe_graph(
        g: &Graph<Multitree, Node<i64>, (), i64>,
        n: usize,
        seed: u64,
        p: f64,
        label: &str,
    ) -> usize {
        assert!(
            g.find_diamond().is_none(),
            "précondition cassée : diamant présent ({label} seed={seed}, n={n}, p={p})"
        );
        let mut pairs: Vec<(i64, i64)> = Vec::new();
        for u in 1..=(n as i64) {
            for v in 1..=(n as i64) {
                if u != v && !g.has_child(u, v) && !g.reaches(v, u) {
                    pairs.push((u, v));
                }
            }
        }
        // n = 32 : échantillonnage déterministe des paires (pas fixe) pour
        // garder le test bien sous 5 s ; n = 8/16 : toutes les paires.
        let stride = if n >= 32 { 8 } else { 1 };
        let mut checked = 0usize;
        for (u, v) in pairs.iter().copied().step_by(stride) {
            let per_link = g.link_creates_diamond(u, v);
            let mut g2 = g.clone();
            bypass_link(&mut g2, u, v);
            let global = g2.find_diamond().is_some();
            assert_eq!(
                per_link, global,
                "désaccord détecteurs ({label} u={u}, v={v}, seed={seed}, n={n}, p={p})"
            );
            checked += 1;
        }
        checked
    }

    /// Borne basse de couverture (arbitrage mainteneur 2026-12-29, Q2) :
    /// 2760 paires sondées à la livraison (compte déterministe : seeds/n/p/
    /// stride fixes). La borne attrape un effondrement SILENCIEUX de
    /// couverture (filtre de paires ou stride rétréci) sans casser sur une
    /// évolution légitime du générateur ou du PRNG — contrairement à un
    /// compte exact pinné.
    const MIN_PAIRES_SONDEES: usize = 2000;

    /// Paramètres de la sonde seedée (partagés par les variantes dormante
    /// et closure fraîche) : 4 seeds x 3 tailles x 2 densités = 24 graphes.
    const SEEDS: [u64; 4] = [42, 7, 123, 2026];
    const NS: [usize; 3] = [8, 16, 32];
    const PS: [f64; 2] = [0.2, 0.5];

    /// Sonde différentielle sur graphes seedés, closure **dormante** (chemin
    /// on-the-fly de `link_creates_diamond`, lignes ~840-851) : le
    /// générateur [`random_multitree`] construit sous contraintes
    /// `Multitree` via `link` — chaque arête passe par `check_link` qui
    /// refuse les diamants — donc le graphe est **sans diamant par
    /// construction** (précondition ré-assertée dans `probe_graph`).
    ///
    /// `add_node` marque la closure stale et rien ne la rebuild pendant la
    /// construction : c'est bien le chemin on-the-fly qui est exercé ici.
    /// La variante closure fraîche est le test suivant.
    #[test]
    fn diamond_detectors_agree_on_seeded_multitrees() {
        let mut checked = 0usize;
        for seed in SEEDS {
            for n in NS {
                for p in PS {
                    let g = random_multitree::<i64>(n, p, seed);
                    checked += probe_graph(&g, n, seed, p, "dormant");
                }
            }
        }
        assert!(
            checked >= MIN_PAIRES_SONDEES,
            "couverture effondrée : {checked} paires sondées (< {MIN_PAIRES_SONDEES})"
        );
    }

    /// Variante **closure fraîche** (arbitrage mainteneur 2026-12-29, Q1) :
    /// mêmes 24 graphes seedés, mais `try_rebuild_closure()` est appelé
    /// avant le sondage — `link_creates_diamond` prend alors son chemin
    /// **closure fraîche** (maps `desc`/`anc` précalculées, lignes ~824-839),
    /// qui est le fast path de production après un rebuild explicite
    /// (check cycle O(1) en moyenne documenté). Cette variante épingle
    /// l'accord de CE chemin avec `find_diamond`, closes la limite
    /// documentée à la livraison de la sonde dormante seule.
    ///
    /// Note : `find_diamond` n'utilise pas la closure (DFS sur les
    /// enfants) et le bypass sur `g2` invalide sa closure sans effet sur
    /// le verdict global — la propriété sondée reste bien définie.
    #[test]
    fn diamond_detectors_agree_on_seeded_multitrees_fresh_closure() {
        let mut checked = 0usize;
        for seed in SEEDS {
            for n in NS {
                for p in PS {
                    let mut g = random_multitree::<i64>(n, p, seed);
                    g.try_rebuild_closure().unwrap();
                    checked += probe_graph(&g, n, seed, p, "fresh");
                }
            }
        }
        assert!(
            checked >= MIN_PAIRES_SONDEES,
            "couverture effondrée (fresh) : {checked} paires sondées (< {MIN_PAIRES_SONDEES})"
        );
    }

    /// Fixtures classiques construites à la main via l'API publique —
    /// attendus vérifiés contre le comportement actuel de
    /// `link_creates_diamond` et `find_diamond` (mêmes verdicts des deux
    /// détecteurs, comme sur la sonde seedée).
    #[test]
    fn diamond_detectors_agree_on_classic_fixtures() {
        // (a) Chaîne 1 -> 2 -> 3, candidat 1 -> 3 : 1 atteint déjà 3 par
        // 1 -> 2 -> 3 ; l'arête directe donnerait deux chemins distincts
        // 1 ⇝ 3 (diamant).
        let mut g: Graph<Multitree, Node, ()> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();
        assert!(g.link_creates_diamond(1, 3));
        let mut g2 = g.clone();
        bypass_link(&mut g2, 1, 3);
        assert!(g2.find_diamond().is_some());

        // (b) Arbre 1 -> 2, 1 -> 3, candidat 2 -> 3 : deux chemins
        // distincts 1 ⇝ 3 (1 -> 3 direct et 1 -> 2 -> 3).
        let mut g: Graph<Multitree, Node, ()> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        assert!(g.link_creates_diamond(2, 3));
        let mut g2 = g.clone();
        bypass_link(&mut g2, 2, 3);
        assert!(g2.find_diamond().is_some());

        // (c) Deux chaînes disjointes 1 -> 2 et 3 -> 4, candidat 2 -> 3 :
        // le graphe résultant 1 -> 2 -> 3 -> 4 est une simple chaîne, sans
        // diamant — les deux détecteurs doivent rendre false / None.
        let mut g: Graph<Multitree, Node, ()> = Graph::new();
        for id in 1..=4 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(3, 4).unwrap();
        assert!(!g.link_creates_diamond(2, 3));
        let mut g2 = g.clone();
        bypass_link(&mut g2, 2, 3);
        assert!(g2.find_diamond().is_none());

        // (d) Candidat 3 -> 1 sur la chaîne 1 -> 2 -> 3 : EXCLU par la
        // précondition `!reaches(v, u)` — il créerait un cycle
        // (3 -> 1 -> 2 -> 3), pas un diamant. C'est le contrat de
        // `check_link` : cycle d'abord, diamant ensuite.
        let mut g: Graph<Multitree, Node, ()> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();
        assert!(
            g.reaches(1, 3),
            "3 -> 1 créerait un cycle : hors du domaine de contrat sondé"
        );
        assert!(matches!(g.link(3, 1), Err(LinkError::Cycle)));
    }
}

/// Moved from tests/model.rs and tests/p0_algo_panics.rs (chantier A2,
/// arbitrage #5): incoherent fixtures (dangling child / hand-edited cycle)
/// need the crate-internal raw adjacency bypass `adj_mut_raw`. The tests
/// still call the same public API they originally tested.
#[cfg(all(test, not(feature = "unchecked")))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod a2_migrated_fixture_tests {
    use super::*;
    use crate::constraints::Dag;

    fn node(id: NodeId, name: &str) -> Node {
        Node::new(id, name)
    }

    fn graph_with(links: &[(NodeId, NodeId)], names: &[(NodeId, &str)]) -> Graph {
        let mut g = Graph::new();
        for (id, name) in names {
            g.add_node(node(*id, name));
        }
        for &(a, b) in links {
            g.link(a, b).unwrap();
        }
        g
    }

    // Valid multitree: 1->{2,7}, 2->4, 6->3, 3->5, cross link 4->5.
    fn p1_graph() -> Graph {
        graph_with(
            &[(1, 2), (1, 7), (2, 4), (6, 3), (3, 5), (4, 5)],
            &[
                (1, "root"),
                (2, "a"),
                (3, "b"),
                (4, "c"),
                (5, "d"),
                (6, "root2"),
                (7, "e"),
            ],
        )
    }

    fn dag_with(links: &[(NodeId, NodeId)], n: NodeId) -> Graph<Dag> {
        let mut g: Graph<Dag> = Graph::new();
        for id in 1..=n {
            g.add_node(node(id, &format!("n{id}")));
        }
        for &(a, b) in links {
            g.link(a, b).unwrap();
        }
        g
    }

    #[test]
    fn check_invariants_healthy_and_broken() {
        let g = p1_graph();
        assert!(g.check_invariants().is_empty());
        // break it: add a dangling child manually through the raw adjacency
        // bypass (chantier A2: the payload mutators are gone)
        let mut bad = g.clone();
        bad.adj_mut_raw(1).unwrap().children.push(999);
        assert!(bad.check_invariants().iter().any(|p| p.contains("999")));
    }

    #[test]
    fn max_antichain_ignores_dangling_descendants() {
        // Incoherent graph built through the raw adjacency bypass (same way
        // as hand edits / unvalidated imports): node 1 has a dangling child
        // 99. `descendant_ids` includes dangling ids; Dilworth must not panic
        // and must ignore them — same result as the coherent graph 1 -> 2.
        let mut g = dag_with(&[(1, 2)], 2);
        g.adj_mut_raw(1).unwrap().children.push(99);
        let coherent = dag_with(&[(1, 2)], 2);
        assert_eq!(g.max_antichain(), coherent.max_antichain());
        assert_eq!(g.min_chain_cover(), coherent.min_chain_cover());
        assert_eq!(g.max_antichain(), vec![2]);
        assert_eq!(g.min_chain_cover(), vec![vec![1, 2]]);
    }

    /// Lot 20, constat P3 n°1 — `dilworth_matching` (chemin de `max_antichain`
    /// / `min_chain_cover`) ne doit pas paniquer sur un graphe incohérent
    /// avec descendant **pendant** : `descendant_ids` s'appuie sur
    /// `bfs_reachable_set` dont le contrat inclut les ids dangling dans le
    /// résultat, donc `pos[&d]` paniquait (« no entry found for key ») alors
    /// que `pos` ne contient que les ids réels du graphe. Post-fix : les ids
    /// dangling sont ignorés (`filter_map(pos.get)`), même résultat que le
    /// graphe cohérent 1→2 : antichaîne `[2]`, couverture `[[1, 2]]`.
    #[test]
    fn probe_dilworth_dangling_descendant_never_panics() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "a"));
        g.add_node(Node::new(2, "b"));
        g.link(1, 2).unwrap();
        g.adj_mut_raw(1).unwrap().children.push(99); // enfant pendant
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            (g.max_antichain(), g.min_chain_cover())
        }));
        match result {
            Ok((a, cover)) => {
                assert_eq!(
                    a,
                    vec![2],
                    "PROBE lot20: ids pendants ignorés → antichaîne [2], obtenu {a:?}"
                );
                assert_eq!(
                    cover,
                    vec![vec![1, 2]],
                    "PROBE lot20: ids pendants ignorés → couverture [[1, 2]], obtenue {cover:?}"
                );
            }
            Err(_) => panic!(
                "PROBE lot20: max_antichain/min_chain_cover a paniqué (pos[&d] sur id dangling) au lieu d'ignorer l'id"
            ),
        }
    }

    #[test]
    fn classify_forest_as_multitree() {
        // forest: two disjoint chains (1 -> 2, 3 -> 4 -> 5) + one isolated node
        let links = [(1, 2), (3, 4), (4, 5)];
        let g = dag_with(&links, 6);
        assert_eq!(g.classify_constraints(), ConstraintClass::Multitree);
        // same raw node/link lists through the public raw-input classifier
        assert_eq!(
            crate::classify_raw_structure(&[1, 2, 3, 4, 5, 6], &links),
            ConstraintClass::Multitree
        );
        // a forest containing a diamond still classifies as Dag …
        let g = dag_with(&[(1, 2), (1, 3), (2, 4), (3, 4), (5, 6)], 6);
        assert!(matches!(
            g.classify_constraints(),
            ConstraintClass::Dag { .. }
        ));
        // … and a forest containing a cycle classifies as Cyclic (cycle built
        // by raw adjacency injection, the documented use case for
        // classification)
        let mut g = dag_with(&[(1, 2), (3, 4)], 4);
        g.adj_mut_raw(2).unwrap().children.push(1); // 2 -> 1 closes the cycle 1->2->1
        assert!(matches!(
            g.classify_constraints(),
            ConstraintClass::Cyclic { .. }
        ));
    }

    /// Asserts a cycle witness is real: every consecutive pair (and
    /// last->first) must be an actual link of the graph.
    fn assert_valid_cycle_witness(g: &Graph<Dag>, cycle: &[NodeId]) {
        assert!(!cycle.is_empty());
        for w in cycle.windows(2) {
            assert!(
                g.has_child(w[0], w[1]),
                "witness step {} -> {} must be a real link",
                w[0],
                w[1]
            );
        }
        assert!(
            g.has_child(*cycle.last().unwrap(), cycle[0]),
            "witness must close the loop"
        );
    }

    #[test]
    fn classify_cycle_with_witness() {
        // Incoherent (cyclic) graph built by raw adjacency injection — the
        // documented use case for classification (unvalidated data).
        let mut g = dag_with(&[(1, 2), (2, 3)], 3);
        g.adj_mut_raw(3).unwrap().children.push(1); // 3 -> 1 closes the cycle 1->2->3->1
        match g.classify_constraints() {
            ConstraintClass::Cyclic { cycle } => {
                assert_valid_cycle_witness(&g, &cycle);
                assert_eq!(cycle.len(), 3);
            }
            other => panic!("expected Cyclic, got {other:?}"),
        }
    }

    #[test]
    fn classify_self_loop() {
        let mut g = dag_with(&[], 1);
        g.adj_mut_raw(1).unwrap().children.push(1); // 1 -> 1
        match g.classify_constraints() {
            ConstraintClass::Cyclic { cycle } => {
                assert_eq!(cycle, vec![1]);
            }
            other => panic!("expected Cyclic, got {other:?}"),
        }
    }
}

/// Moved from tests/p0_weight_integrity.rs and tests/transaction.rs
/// (chantier A2, arbitrage #5): the incoherent fixtures (weightless or
/// dangling links) need the crate-internal raw adjacency bypass
/// `adj_mut_raw` — the public API validates every link and always stores a
/// weight. The tests still call the same public API they originally tested.
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod p0_weight_integrity_tests {
    use super::*;
    use crate::constraints::Multitree;

    /// Builds a `Multitree` graph with `i32` weights from (id, name) nodes and
    /// (origin, dest, weight) links.
    fn weighted_graph(
        nodes: &[(i64, &str)],
        links: &[(i64, i64, i32)],
    ) -> Graph<Multitree, Node, i32> {
        let mut g: Graph<Multitree, Node, i32> = Graph::new();
        for &(id, name) in nodes {
            g.add_node(Node::new(id, name));
        }
        for &(o, d, w) in links {
            g.link_weighted(o, d, w).expect("valid weighted link");
        }
        g
    }

    /// Incoherent graph: one symmetric weightless link `1 -> 2` through the
    /// raw adjacency bypass (the way incoherent graphs arise in practice:
    /// hand edits, unvalidated imports).
    fn weightless_link_graph() -> Graph<Multitree, Node, i32> {
        let mut g: Graph<Multitree, Node, i32> = Graph::new();
        g.add_node(Node::new(1, "n1"));
        g.add_node(Node::new(2, "n2"));
        g.adj_mut_raw(1).unwrap().children.push(2);
        g.adj_mut_raw(2).unwrap().parents.push(1);
        g
    }

    #[test]
    fn meld_refuses_a_weightless_link_atomically() {
        // Fail-closed: a weightless link of `other` (incoherent input) is
        // refused with a deterministic witness in `other`'s id space, and the
        // original graph is strictly unchanged.
        let mut a = weighted_graph(&[(1, "root")], &[]);
        let before = a.clone();
        let b = weightless_link_graph();
        let err = a.meld(&b).unwrap_err();
        assert_eq!(
            err,
            LinkError::MissingWeight {
                origin: 1,
                destination: 2,
            }
        );
        assert_eq!(a, before, "meld must be atomic on error");
        // Deterministic witness: same input, same error.
        let mut a2 = weighted_graph(&[(1, "root")], &[]);
        assert_eq!(a2.meld(&b).unwrap_err(), err);
    }

    #[test]
    fn duplicate_subtree_refuses_a_weightless_internal_link_atomically() {
        // Fail-closed: an internal link of the copied subtree without a weight
        // entry is refused; the original graph is strictly unchanged.
        let mut g = weighted_graph(&[(1, "r"), (2, "a"), (3, "b")], &[(1, 2, 10)]);
        // Make the internal link 2 -> 3 weightless through the raw bypass.
        g.add_node(Node::new(3, "b2"));
        g.adj_mut_raw(2).unwrap().children.push(3);
        g.adj_mut_raw(3).unwrap().parents.push(2);
        let before = g.clone();
        let err = g.duplicate_subtree(2, 1).unwrap_err();
        assert_eq!(
            err,
            LinkError::MissingWeight {
                origin: 2,
                destination: 3,
            }
        );
        assert_eq!(g, before, "duplicate_subtree must be atomic on error");
    }

    #[test]
    fn validate_global_rejects_a_link_without_weight() {
        // Defect (note 105): two symmetric payloads carrying 1 -> 2 with no
        // entry in `weights` passed validate_global (only weight -> link was
        // checked, not link -> weight).
        let g = weightless_link_graph();
        assert_eq!(
            g.validate_global(),
            Err(ValidationError::MissingWeight { from: 1, to: 2 })
        );
    }

    #[test]
    fn unlink_on_dangling_adjacency_returns_err_without_panicking() {
        // Defect (note 105): unlink(1, 99) panicked on `.expect("dest in
        // graph")` after a dangling adjacency was created through the bypass.
        let mut g: Graph<Multitree, Node, i32> = Graph::new();
        g.add_node(Node::new(1, "n1"));
        g.adj_mut_raw(1).unwrap().children.push(99);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| g.unlink(1, 99)));
        match result {
            Ok(Err(LinkError::NodeNotFound(99))) => {} // structured error
            Ok(other) => panic!("expected NodeNotFound(99), got {other:?}"),
            Err(_) => panic!("unlink(1, 99) panicked on a dangling adjacency"),
        }
    }

    // --- Bounded sweep (plan MR 1 §5): neighbouring transformations that
    // --- enumerated the weight table now refuse weightless links fail-closed.

    #[test]
    fn union_refuses_a_weightless_link_of_the_other_graph() {
        // Disjoint id sets (union requires them), weightless link in `other`.
        let a = weighted_graph(&[(10, "a")], &[]);
        let b = weightless_link_graph();
        assert_eq!(
            a.union(&b).unwrap_err(),
            UnionError::InvalidLink(LinkError::MissingWeight {
                origin: 1,
                destination: 2,
            })
        );
    }

    #[test]
    fn intersection_refuses_a_weightless_common_link() {
        let a = weightless_link_graph();
        let b = weightless_link_graph();
        assert_eq!(
            a.intersection(&b).unwrap_err(),
            LinkError::MissingWeight {
                origin: 1,
                destination: 2,
            }
        );
    }

    #[test]
    fn difference_refuses_a_weightless_surviving_link() {
        let a = weightless_link_graph();
        let b: Graph<Multitree, Node, i32> = Graph::new(); // nothing removed
        assert_eq!(
            a.difference(&b).unwrap_err(),
            LinkError::MissingWeight {
                origin: 1,
                destination: 2,
            }
        );
    }

    #[test]
    fn contract_nodes_refuses_a_weightless_incident_link() {
        // keep=1, merge=2; the weightless incident link is 4 -> 2 (a parent
        // of merge different from keep — edges between keep and merge are
        // dropped by semantics and need no weight).
        let mut g = weighted_graph(&[(1, "k"), (2, "m"), (3, "c"), (4, "p")], &[(2, 3, 7)]);
        g.adj_mut_raw(4).unwrap().children.push(2);
        g.adj_mut_raw(2).unwrap().parents.push(4);
        let before = g.clone();
        assert_eq!(
            g.contract_nodes(1, 2).unwrap_err(),
            ContractError::InvalidLink(LinkError::MissingWeight {
                origin: 4,
                destination: 2,
            })
        );
        assert_eq!(g, before, "contract_nodes must be atomic on error");
    }

    /// Moved from tests/transaction.rs: `other` with a dangling child
    /// (incoherent import via the raw bypass): meld must error and leave
    /// self unchanged.
    #[cfg(not(feature = "unchecked"))]
    #[test]
    fn meld_remains_atomic_through_the_transaction() {
        let mut g: Graph<Multitree> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        let before = g.nodes().clone();

        let mut other: Graph<Multitree> = Graph::new();
        for id in 10..=11 {
            other.add_node(Node::new(id, format!("n{id}")));
        }
        other.link(10, 11).unwrap();
        other.adj_mut_raw(11).unwrap().children.push(99); // dangling

        assert!(g.meld(&other).is_err());
        assert_eq!(g.nodes(), &before, "meld leaked partial writes");
        assert!(g.get(10).is_none());
    }
}
