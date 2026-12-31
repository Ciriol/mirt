//! Types du modèle mirt : identifiants de nœuds, nœuds, payloads, statuts
//! et erreurs. Déplacé depuis `model.rs` — chantier A4 lot 1 (note vault 127,
//! arbitrages actés 2026-12-31) ; les chemins publics sont préservés par les
//! ré-exports de `model/mod.rs`.

use std::fmt;

#[allow(unused_imports)] // liens intra-doc [`Graph`]… dans les docs déplacées
use super::Graph;
use super::is_date_name;
#[allow(unused_imports)] // lien intra-doc [`Multitree`] dans les docs déplacées
use crate::constraints::Multitree;
#[cfg(feature = "dates")]
use crate::date::{self, parse_date};
use crate::index::IndexType;
#[allow(unused_imports)] // lien intra-doc [`Deref`] dans les docs déplacées
use std::ops::Deref;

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
///
/// Hook implementations must be deterministic and free of payload side
/// effects (apart from writing to the `Hasher` passed to `label_hash`).
/// Sharing mutable state between payloads so that updating one node changes
/// another node's `id`, `is_date_node` or `label_hash` result is outside the
/// `Graph` contract: incremental validation relies on this purity.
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
