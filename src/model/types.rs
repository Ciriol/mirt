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
///
/// [`Graph::update_payload`] makes the related cloning requirement explicit:
/// its `deep_clone` callback must return a candidate whose mutable state is
/// independent of the source payload and every external owner. A derived or
/// shallow `Clone` containing
/// `Rc<RefCell<_>>`, `Rc<Cell<_>>` or `Arc<Mutex<_>>` does not satisfy that
/// contract; the caller must provide a genuinely deep copy.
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
    /// Hash the payload into WL and canonical-form labelling. Default: hash
    /// nothing (structure-only hashing); [`Node`] hashes `(name, alias)`.
    /// Labels are `u64` colors: collisions are possible, so canonical-form
    /// equality is exact for the label-hash-colored representation, not for
    /// arbitrary payloads with colliding hashes.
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
/// - [`NodeData::label_hash`] hashes nothing: WL fingerprints and canonical
///   forms of `PayloadNode` graphs are structure-only and do not depend on `T`.
///   A payload-sensitive hash requires a manual `NodeData` impl.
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
    // WL fingerprints and canonical forms stay structure-only.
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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod payload_node_tests {
    use super::super::*;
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
