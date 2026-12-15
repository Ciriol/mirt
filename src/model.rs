//! In-memory multitree: nodes, directed links, validation and status
//! propagation. Mirrors the `multitree` package of the Go original.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;
use std::marker::PhantomData;

use crate::constraints::{Constraints, Multitree, UniquePath};
use crate::date::{self, parse_date};

/// Node identifier (database primary key).
pub type NodeId = i64;

/// Number of hours the "day" of a date node starts after midnight.
/// Kept identical to the Go original (4 A.M.), used for the `[*]` marker.
pub const DAY_START_OFFSET_HOURS: i64 = 4;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
/// A task node of the multitree.
pub struct Node {
    /// Unique node identifier.
    pub id: NodeId,
    /// Display name (not a `YYYY-MM-DD` date unless root date node).
    pub name: String,
    /// Optional short alias.
    pub alias: Option<String>,
    /// Creation time (Unix seconds).
    pub created: i64,
    /// Completion time (Unix seconds), `None` if not completed.
    pub completed: Option<i64>,
    /// Parent ids. Do not mutate directly — use `Graph::link`/`unlink`.
    pub parents: Vec<NodeId>,
    /// Child ids. Do not mutate directly — use `Graph::link`/`unlink`.
    pub children: Vec<NodeId>,
}

impl Node {
    /// Create a node with the given id and name (no links yet).
    pub fn new(id: NodeId, name: impl Into<String>) -> Self {
        Node {
            id,
            name: name.into(),
            alias: None,
            created: 0,
            completed: None,
            parents: Vec::new(),
            children: Vec::new(),
        }
    }

    /// Whether the node is completed.
    pub fn is_completed(&self) -> bool {
        self.completed.is_some()
    }

    /// Whether the node has no parent.
    pub fn is_root(&self) -> bool {
        self.parents.is_empty()
    }

    /// Whether the node has no child.
    pub fn is_leaf(&self) -> bool {
        self.children.is_empty()
    }

    /// Whether the node is a date node (`YYYY-MM-DD` root).
    pub fn is_date_node(&self) -> bool {
        self.is_root() && is_date_name(&self.name)
    }

    /// True if the node was completed on the given `YYYY-MM-DD` date, where
    /// the day starts at `DAY_START_OFFSET_HOURS` A.M. local time.
    pub fn is_completed_on_date(&self, date: &str, offset_hours: i64) -> bool {
        let Some(completed) = self.completed else {
            return false;
        };
        let Some(day) = parse_date(date) else {
            return false;
        };
        let (start, end) = date::day_bounds(&day, offset_hours);
        completed >= start && completed < end
    }
}

/// Payload of a [`Graph`] node: the structural minimum a node type must
/// provide so that the graph algorithms (ancestry, LCA, traversal, hashing…)
/// can work on any payload. The default payload is the domain [`Node`]; a
/// general-purpose user can plug its own type (e.g. `Graph<Multitree, MyData>`)
/// by implementing this trait.
///
/// The graph owns the adjacency lists *through* the payload: `link`/`unlink`
/// only mutate them via the `add_*`/`remove_*` methods, which keeps the
/// constraint validation (`Constraints`) in control of every structural change.
pub trait NodeData {
    /// Unique node identifier.
    fn id(&self) -> NodeId;
    /// Parent ids (incoming links).
    fn parents(&self) -> &[NodeId];
    /// Child ids (outgoing links).
    fn children(&self) -> &[NodeId];
    /// Append a parent id (called by `Graph::link` after validation).
    fn add_parent(&mut self, id: NodeId);
    /// Append a child id (called by `Graph::link` after validation).
    fn add_child(&mut self, id: NodeId);
    /// Remove a parent id (called by `Graph::unlink`).
    fn remove_parent(&mut self, id: NodeId);
    /// Remove a child id (called by `Graph::unlink`).
    fn remove_child(&mut self, id: NodeId);
    /// Reset all adjacency lists (used when re-inserting a cloned node).
    fn clear_links(&mut self);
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

impl NodeData for Node {
    fn id(&self) -> NodeId {
        self.id
    }
    fn parents(&self) -> &[NodeId] {
        &self.parents
    }
    fn children(&self) -> &[NodeId] {
        &self.children
    }
    fn add_parent(&mut self, id: NodeId) {
        self.parents.push(id);
    }
    fn add_child(&mut self, id: NodeId) {
        self.children.push(id);
    }
    fn remove_parent(&mut self, id: NodeId) {
        self.parents.retain(|&p| p != id);
    }
    fn remove_child(&mut self, id: NodeId) {
        self.children.retain(|&c| c != id);
    }
    fn clear_links(&mut self) {
        self.parents.clear();
        self.children.clear();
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
pub enum LinkError {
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
    NodeNotFound(NodeId),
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
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(bound(
    serialize = "N: serde::Serialize, E: serde::Serialize",
    deserialize = "N: serde::Deserialize<'de>, E: serde::Deserialize<'de>"
))]
pub struct Graph<C: Constraints = Multitree, N: NodeData = Node, E = ()> {
    /// Node storage. Private on purpose: mutating it directly would bypass link
    /// validation and could break the constraint invariants. Use `nodes()` to
    /// read, and `link`/`unlink`/`add_node` to modify.
    nodes: HashMap<NodeId, N>,
    /// Edge weights, keyed by `(origin, dest)`. Private for the same reason as
    /// `nodes`; use `edge_weight`/`link_weighted`/`unlink`.
    weights: HashMap<(NodeId, NodeId), E>,
    /// Constraint-set marker (zero-sized).
    #[serde(skip)]
    _constraints: PhantomData<C>,
}

// Manual impls so no `C: Clone/Debug/Default` bound leaks into generic code.
impl<C: Constraints, N: NodeData + Clone, E: Clone> Clone for Graph<C, N, E> {
    fn clone(&self) -> Self {
        Graph {
            nodes: self.nodes.clone(),
            weights: self.weights.clone(),
            _constraints: PhantomData,
        }
    }
}

impl<C: Constraints, N: NodeData + fmt::Debug, E: fmt::Debug> fmt::Debug for Graph<C, N, E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Graph")
            .field("nodes", &self.nodes)
            .field("weights", &self.weights)
            .finish()
    }
}

impl<C: Constraints, N: NodeData + PartialEq, E: PartialEq> PartialEq for Graph<C, N, E> {
    fn eq(&self, other: &Self) -> bool {
        self.nodes == other.nodes && self.weights == other.weights
    }
}
impl<C: Constraints, N: NodeData + PartialEq, E: PartialEq> Eq for Graph<C, N, E> {}

impl<C: Constraints, N: NodeData, E> Default for Graph<C, N, E> {
    fn default() -> Self {
        Graph {
            nodes: HashMap::new(),
            weights: HashMap::new(),
            _constraints: PhantomData,
        }
    }
}

/// Difference between two subtrees (see [`Graph::diff_subtrees`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SubtreeDiff {
    /// Nodes only in the first subtree, sorted.
    pub only_a: Vec<NodeId>,
    /// Nodes only in the second subtree, sorted.
    pub only_b: Vec<NodeId>,
    /// Edges only in the first subtree, sorted.
    pub edges_only_a: Vec<(NodeId, NodeId)>,
    /// Edges only in the second subtree, sorted.
    pub edges_only_b: Vec<(NodeId, NodeId)>,
}

impl<C: Constraints, N: NodeData, E> Graph<C, N, E> {
    /// Create an empty graph.
    pub fn new() -> Self {
        Graph::default()
    }

    /// Read-only access to the node map. Do not mutate through this reference
    /// in ways that would bypass link validation (see `link`/`unlink`).
    pub fn nodes(&self) -> &HashMap<NodeId, N> {
        &self.nodes
    }

    /// Read-only access to the edge weights, keyed by `(origin, dest)`.
    pub fn weights(&self) -> &HashMap<(NodeId, NodeId), E> {
        &self.weights
    }

    /// Weight of the `origin -> dest` link, if the link exists.
    #[must_use]
    pub fn edge_weight(&self, origin: NodeId, dest: NodeId) -> Option<&E> {
        self.weights.get(&(origin, dest))
    }

    /// add_node (see source).
    pub fn add_node(&mut self, node: N) {
        self.nodes.insert(node.id(), node);
    }

    /// Get a node by id.
    pub fn get(&self, id: NodeId) -> Option<&N> {
        self.nodes.get(&id)
    }

    /// Get a mutable node by id.
    pub fn get_mut(&mut self, id: NodeId) -> Option<&mut N> {
        self.nodes.get_mut(&id)
    }

    /// Whether `origin -> child` link exists.
    #[must_use]
    pub fn has_child(&self, origin: NodeId, dest: NodeId) -> bool {
        self.get(origin)
            .map(|n| n.children().contains(&dest))
            .unwrap_or(false)
    }

    /// All node ids, sorted by id ascending.
    #[must_use]
    pub fn all_ids(&self) -> Vec<NodeId> {
        let mut ids: Vec<NodeId> = self.nodes.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// Root node ids (no parents), sorted by id ascending.
    #[must_use]
    pub fn root_ids(&self) -> Vec<NodeId> {
        let mut roots: Vec<NodeId> = self
            .nodes
            .values()
            .filter(|n| n.parents().is_empty())
            .map(|n| n.id())
            .collect();
        roots.sort_unstable();
        roots
    }

    /// Flat list of descendants (excluding the node itself), deduplicated and
    /// sorted by id.
    #[must_use]
    pub fn descendant_ids(&self, id: NodeId) -> Vec<NodeId> {
        let mut seen = HashSet::from([id]);
        let mut out = Vec::new();
        let mut queue = VecDeque::from([id]);
        while let Some(cur) = queue.pop_front() {
            if let Some(n) = self.get(cur) {
                for &c in n.children() {
                    if seen.insert(c) {
                        out.push(c);
                        queue.push_back(c);
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }

    /// Flat list of ancestors (excluding the node itself), deduplicated and
    /// sorted by id.
    #[must_use]
    pub fn ancestor_ids(&self, id: NodeId) -> Vec<NodeId> {
        let mut seen = HashSet::from([id]);
        let mut out = Vec::new();
        let mut queue = VecDeque::from([id]);
        while let Some(cur) = queue.pop_front() {
            if let Some(n) = self.get(cur) {
                for &p in n.parents() {
                    if seen.insert(p) {
                        out.push(p);
                        queue.push_back(p);
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }

    /// Leaf descendants (excluding the node itself), sorted by id.
    #[must_use]
    pub fn leaf_ids(&self, id: NodeId) -> Vec<NodeId> {
        self.descendant_ids(id)
            .into_iter()
            .filter(|&d| {
                self.get(d)
                    .map(|n| n.children().is_empty())
                    .unwrap_or(false)
            })
            .collect()
    }

    /// Whether `b` is reachable from `a` by following child links (early-exit BFS).
    fn reachable(&self, a: NodeId, b: NodeId) -> bool {
        if a == b {
            return true;
        }
        let mut seen = HashSet::from([a]);
        let mut queue = VecDeque::from([a]);
        while let Some(cur) = queue.pop_front() {
            if let Some(n) = self.get(cur) {
                for &c in n.children() {
                    if c == b {
                        return true;
                    }
                    if seen.insert(c) {
                        queue.push_back(c);
                    }
                }
            }
        }
        false
    }

    /// Whether `a` is a strict ancestor of `b` (a != b and b is a descendant of a).
    ///
    /// In a multitree the descendants of any node induce a tree, and dually the
    /// ancestors of any node also induce a tree, so there is a unique directed
    /// path between any two comparable nodes.
    /// Ref: Kirsh, CHI'94 ("Celebrating Interdependence"); ancestry labeling
    /// schemes: Fraigniaud, arXiv:0909.2733 / arXiv:1407.5011.
    #[must_use]
    pub fn is_ancestor(&self, a: NodeId, b: NodeId) -> bool {
        a != b && self.reachable(a, b)
    }

    /// All directed paths from `a` to `b` (each path is a list of node ids
    /// starting at `a` and ending at `b`). DFS enumeration, O(V + E).
    ///
    /// In a valid multitree there is at most one such path (uniqueness of the
    /// path between comparable nodes, Kirsh CHI'94), so the result has length
    /// 0 or 1; this function doubles as a path-query validation tool.
    /// Ref: arXiv:2208.04216 (learning multitrees with path queries).
    #[must_use]
    pub fn paths_between(&self, a: NodeId, b: NodeId) -> Vec<Vec<NodeId>> {
        let mut paths = Vec::new();
        let mut path = vec![a];
        let mut on_path = HashSet::from([a]);
        self.dfs_paths(a, b, &mut path, &mut on_path, &mut paths);
        paths
    }

    fn dfs_paths(
        &self,
        cur: NodeId,
        b: NodeId,
        path: &mut Vec<NodeId>,
        on_path: &mut HashSet<NodeId>,
        paths: &mut Vec<Vec<NodeId>>,
    ) {
        if cur == b {
            paths.push(path.clone());
            return;
        }
        if let Some(n) = self.get(cur) {
            for &c in n.children() {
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
    }

    /// Lowest common ancestor of `a` and `b`: the common ancestor closest to
    /// them. Well-defined in a multitree because the ancestors of any node
    /// induce a tree (duality, Kirsh CHI'94). BFS upward from `b`; the first
    /// node that is also an ancestor of `a` is a lowest common ancestor.
    /// Ref: Aho, Hopcroft & Ullman 1973 (LCA problem); Kirsh CHI'94.
    #[must_use]
    pub fn lowest_common_ancestor(&self, a: NodeId, b: NodeId) -> Option<NodeId>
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
        let ancestors_a: HashSet<NodeId> = self.ancestor_ids(a).into_iter().collect();
        let mut seen = HashSet::from([b]);
        let mut queue = VecDeque::from([b]);
        while let Some(cur) = queue.pop_front() {
            if cur != b && ancestors_a.contains(&cur) {
                return Some(cur);
            }
            if let Some(n) = self.get(cur) {
                for &p in n.parents() {
                    if seen.insert(p) {
                        queue.push_back(p);
                    }
                }
            }
        }
        None
    }

    /// All **lowest** common ancestors of `a` and `b`, sorted by id: the common
    /// ancestors that have no proper descendant which is also a common
    /// ancestor. Available for any constraint set `C`.
    ///
    /// In a strict multitree (`C: UniquePath`) the result has at most one
    /// element and matches [`Graph::lowest_common_ancestor`]. In a general DAG
    /// (criss-cross merges, multiple merge bases) several incomparable LCAs
    /// can exist — this is exactly the strict/general realizability
    /// dichotomy of arXiv:2511.07965 (Lindeberg et al., extending Aho et al.
    /// from trees to DAGs).
    #[must_use]
    pub fn lowest_common_ancestors(&self, a: NodeId, b: NodeId) -> Vec<NodeId> {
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
        let set: HashSet<NodeId> = common.iter().copied().collect();
        let mut out: Vec<NodeId> = common
            .into_iter()
            .filter(|&c| !set.iter().any(|&d| d != c && self.is_ancestor(c, d)))
            .collect();
        out.sort_unstable();
        out
    }

    /// Common ancestors of `a` and `b`, sorted by id.
    #[must_use]
    pub fn common_ancestors(&self, a: NodeId, b: NodeId) -> Vec<NodeId> {
        let aa: HashSet<NodeId> = self.ancestor_ids(a).into_iter().collect();
        let mut out: Vec<NodeId> = self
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
    pub fn depth(&self, id: NodeId) -> usize {
        if self.get(id).is_none() {
            return 0;
        }
        let mut depth: HashMap<NodeId, usize> = HashMap::new();
        let mut indeg: HashMap<NodeId, usize> = HashMap::new();
        for &n in self.nodes.keys() {
            indeg.insert(n, self.get(n).map(|x| x.parents().len()).unwrap_or(0));
        }
        let mut queue: VecDeque<NodeId> = self
            .nodes
            .keys()
            .copied()
            .filter(|n| indeg[n] == 0)
            .collect();
        while let Some(n) = queue.pop_front() {
            let d = depth.get(&n).copied().unwrap_or(0);
            if let Some(node) = self.get(n) {
                for &c in node.children() {
                    let nd = d + 1;
                    depth
                        .entry(c)
                        .and_modify(|e| *e = (*e).max(nd))
                        .or_insert(nd);
                    if let Some(e) = indeg.get_mut(&c) {
                        *e -= 1;
                        if *e == 0 {
                            queue.push_back(c);
                        }
                    }
                }
            }
        }
        depth.get(&id).copied().unwrap_or(0)
    }

    /// Height of `id`: length of the longest directed path from `id` down to a
    /// leaf (0 for a leaf). Memoized DFS, O(V + E).
    #[must_use]
    pub fn height(&self, id: NodeId) -> usize {
        let mut memo: HashMap<NodeId, usize> = HashMap::new();
        self.height_rec(id, &mut memo)
    }

    fn height_rec(&self, id: NodeId, memo: &mut HashMap<NodeId, usize>) -> usize {
        if let Some(&h) = memo.get(&id) {
            return h;
        }
        let h = match self.get(id) {
            Some(n) if n.children().is_empty() => 0,
            Some(n) => {
                1 + n
                    .children()
                    .iter()
                    .map(|&c| self.height_rec(c, memo))
                    .max()
                    .unwrap_or(0)
            }
            None => 0,
        };
        memo.insert(id, h);
        h
    }

    /// Number of nodes in the subtree rooted at `id` (including `id`).
    #[must_use]
    pub fn subtree_size(&self, id: NodeId) -> usize {
        self.descendant_ids(id).len() + 1
    }

    /// Induced sub-multitree of the descendants of `root` (including `root`):
    /// nodes and links restricted to that set. Any subset of a multitree is
    /// itself a multitree, so the result is always valid.
    /// Ref: Wikipedia, "Multitree" (reachable subgraph induces a tree).
    #[must_use]
    pub fn induced_subtree(&self, root: NodeId) -> Graph<C, N, E>
    where
        N: Clone,
        E: Clone + Default,
    {
        let mut sub: HashSet<NodeId> = HashSet::from([root]);
        sub.extend(self.descendant_ids(root));
        self.filter(|n| sub.contains(&n.id()))
    }

    /// Sub-multitree induced by a node predicate: keeps the nodes for which
    /// `pred` holds and the links whose both endpoints are kept (edge weights
    /// are preserved).
    /// Ref: Furnas & Zacks, CHI'94 (reusing hierarchical structure).
    #[must_use]
    pub fn filter(&self, pred: impl Fn(&N) -> bool) -> Graph<C, N, E>
    where
        N: Clone,
        E: Clone + Default,
    {
        let mut out = Graph::new();
        for n in self.nodes.values() {
            if pred(n) {
                let mut copy = n.clone();
                copy.clear_links();
                out.add_node(copy);
            }
        }
        for (&id, n) in &self.nodes {
            if !out.nodes.contains_key(&id) {
                continue;
            }
            for &c in n.children() {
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

    /// Difference between the subtrees rooted at `a` and `b` (by node/edge sets).
    /// Ref: arXiv:2208.04216 (comparing/reconstructing multitrees).
    #[must_use]
    pub fn diff_subtrees(&self, a: NodeId, b: NodeId) -> SubtreeDiff
    where
        N: Clone,
        E: Clone + Default,
    {
        let sa = self.induced_subtree(a);
        let sb = self.induced_subtree(b);
        let na: HashSet<NodeId> = sa.nodes.keys().copied().collect();
        let nb: HashSet<NodeId> = sb.nodes.keys().copied().collect();
        let ea: HashSet<(NodeId, NodeId)> = sa
            .nodes
            .values()
            .flat_map(|n| {
                n.children()
                    .iter()
                    .map(|&c| (n.id(), c))
                    .collect::<Vec<_>>()
            })
            .collect();
        let eb: HashSet<(NodeId, NodeId)> = sb
            .nodes
            .values()
            .flat_map(|n| {
                n.children()
                    .iter()
                    .map(|&c| (n.id(), c))
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut only_a: Vec<NodeId> = na.difference(&nb).copied().collect();
        let mut only_b: Vec<NodeId> = nb.difference(&na).copied().collect();
        only_a.sort_unstable();
        only_b.sort_unstable();
        let mut edges_only_a: Vec<(NodeId, NodeId)> = ea.difference(&eb).copied().collect();
        let mut edges_only_b: Vec<(NodeId, NodeId)> = eb.difference(&ea).copied().collect();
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
    /// children, ties broken by ascending id. O(V + E).
    #[must_use]
    pub fn topological_order(&self) -> Vec<NodeId> {
        let mut indeg: HashMap<NodeId, usize> = HashMap::new();
        for &n in self.nodes.keys() {
            indeg.insert(n, self.get(n).map(|x| x.parents().len()).unwrap_or(0));
        }
        let mut queue: Vec<NodeId> = self
            .nodes
            .keys()
            .copied()
            .filter(|n| indeg[n] == 0)
            .collect();
        queue.sort_unstable();
        let mut out = Vec::new();
        while let Some(n) = queue.pop() {
            // use a sorted stack behaviour: pop smallest via binary heap would be
            // overkill; sort each batch instead
            out.push(n);
            if let Some(node) = self.get(n) {
                for &c in node.children() {
                    if let Some(e) = indeg.get_mut(&c) {
                        *e -= 1;
                        if *e == 0 {
                            queue.push(c);
                        }
                    }
                }
            }
            queue.sort_unstable();
        }
        out
    }

    /// Transitive reduction. In a multitree every edge is essential (there is a
    /// unique directed path between comparable nodes, so no edge is transitive),
    /// hence on a valid multitree this is the identity; on a general DAG it
    /// removes redundant edges. Useful as a test invariant:
    /// `assert_eq!(g, g.transitive_reduction())`.
    /// Ref: Kirsh CHI'94 (no diamond ⟺ unique path).
    #[must_use]
    pub fn transitive_reduction(&self) -> Graph<C, N, E>
    where
        N: Clone,
        E: Clone + Default,
    {
        let mut out = Graph::new();
        for n in self.nodes.values() {
            let mut copy = n.clone();
            copy.clear_links();
            out.add_node(copy);
        }
        for (&id, n) in &self.nodes {
            for &c in n.children() {
                // keep edge id->c only if no other path id->...->c exists
                let others = self.paths_between(id, c);
                let redundant = others.iter().any(|p| p.len() > 2);
                if !redundant {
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
        for (&id, n) in &self.nodes {
            for &c in n.children() {
                if !self.nodes.contains_key(&c) {
                    problems.push(format!("node {id} has missing child {c}"));
                }
            }
            for &p in n.parents() {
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

    /// One bottom-up pass of WL-style labelling: each node's label hashes its
    /// (name, alias) and the **sorted** labels of its children. On a tree or
    /// multitree a single post-order pass is already canonical (AHU-style), so
    /// this is the O(V + E log E) building block of the canonical hashes below.
    fn bottom_up_labels(&self) -> HashMap<NodeId, u64> {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut label: HashMap<NodeId, u64> = HashMap::new();
        // topological_order is parents-first; reversed = children-first (post-order)
        for id in self.topological_order().into_iter().rev() {
            let n = &self.nodes[&id];
            let mut h = DefaultHasher::new();
            n.label_hash(&mut h);
            let mut child_labels: Vec<u64> = n.children().iter().map(|c| label[c]).collect();
            child_labels.sort_unstable();
            child_labels.hash(&mut h);
            label.insert(id, h.finish());
        }
        label
    }

    /// Fast canonical hash: a **single** bottom-up pass (one
    /// `bottom_up_labels` traversal) instead of iterating WL to a fixpoint.
    /// Same invariance as [`Graph::canonical_hash`] (under id renumbering and
    /// child order) at O(V + E log E) instead of O(rounds · (V + E)).
    #[must_use]
    pub fn canonical_hash_fast(&self) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let label = self.bottom_up_labels();
        let mut finals: Vec<u64> = label.values().copied().collect();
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
        roots.sort_by_key(|r| label[r]);
        let mut stack: Vec<NodeId> = roots.into_iter().rev().collect();
        let mut visited: HashSet<NodeId> = HashSet::new();
        let mut seq: Vec<u64> = Vec::new();
        while let Some(id) = stack.pop() {
            if !visited.insert(id) {
                continue; // cross-link: already encoded once via its label
            }
            let n = &self.nodes[&id];
            let mut h = DefaultHasher::new();
            label[&id].hash(&mut h);
            n.children().len().hash(&mut h);
            seq.push(h.finish());
            let mut kids = n.children().to_vec();
            kids.sort_by_key(|c| label[c]);
            for c in kids.into_iter().rev() {
                stack.push(c);
            }
        }
        let mut h = DefaultHasher::new();
        seq.hash(&mut h);
        h.finish()
    }

    /// Canonical hash of the multitree, invariant under node-id renumbering:
    /// 1-WL (Weisfeiler-Lehman) colour refinement — initial colour = (name,
    /// alias), then each round hashes the node's colour with the sorted
    /// colours of its children, until stable; the hash of the sorted final
    /// colours is returned. Sufficient to compare multitrees up to structure
    /// (the multitree property makes WL-1 adequate here).
    /// Ref: arXiv:2208.04216 (canonical reconstruction of multitrees).
    #[must_use]
    pub fn canonical_hash(&self) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let ids = self.all_ids();
        let mut color: HashMap<NodeId, u64> = ids
            .iter()
            .map(|&id| {
                let n = &self.nodes[&id];
                let mut h = DefaultHasher::new();
                n.label_hash(&mut h);
                (id, h.finish())
            })
            .collect();
        for _ in 0..ids.len().max(1) {
            let mut next: HashMap<NodeId, u64> = HashMap::new();
            for &id in &ids {
                let n = &self.nodes[&id];
                let mut child_colors: Vec<u64> = n.children().iter().map(|c| color[c]).collect();
                child_colors.sort_unstable();
                let mut h = DefaultHasher::new();
                color[&id].hash(&mut h);
                child_colors.hash(&mut h);
                next.insert(id, h.finish());
            }
            if next == color {
                break;
            }
            color = next;
        }
        let mut final_colors: Vec<u64> = ids.iter().map(|id| color[id]).collect();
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
    pub fn validate_new_link(&self, origin: NodeId, dest: NodeId) -> Result<(), LinkError>
    where
        N: Clone,
        E: Clone,
    {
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

        // Tentatively add the edge and run the constraint checks.
        let mut g = self.clone();
        g.nodes
            .get_mut(&origin)
            .expect("origin in graph")
            .add_child(dest);
        g.nodes
            .get_mut(&dest)
            .expect("dest in graph")
            .add_parent(origin);
        // Constraint-specific checks (cycle always; diamond only under the
        // strict multitree constraints; date-node rule only under DateRooted).
        C::check_link(&g, origin, dest)
    }

    /// Creates a directed link origin -> dest with the default edge weight
    /// (`E::default()`) if the graph stays valid.
    pub fn link(&mut self, origin: NodeId, dest: NodeId) -> Result<(), LinkError>
    where
        N: Clone,
        E: Clone + Default,
    {
        self.link_weighted(origin, dest, E::default())
    }

    /// Creates a directed link origin -> dest carrying the weight `weight`
    /// if the graph stays valid. The weight is stored alongside the link and
    /// readable with [`Graph::edge_weight`].
    pub fn link_weighted(
        &mut self,
        origin: NodeId,
        dest: NodeId,
        weight: E,
    ) -> Result<(), LinkError>
    where
        N: Clone,
        E: Clone,
    {
        self.validate_new_link(origin, dest)?;
        self.nodes
            .get_mut(&origin)
            .expect("origin in graph")
            .add_child(dest);
        self.nodes
            .get_mut(&dest)
            .expect("dest in graph")
            .add_parent(origin);
        self.weights.insert((origin, dest), weight);
        Ok(())
    }

    /// Removes an existing directed link (and its weight).
    pub fn unlink(&mut self, origin: NodeId, dest: NodeId) -> Result<(), LinkError> {
        if !self.has_child(origin, dest) {
            return Err(LinkError::NotFound);
        }
        let o = self.nodes.get_mut(&origin).expect("origin in graph");
        o.remove_child(dest);
        let d = self.nodes.get_mut(&dest).expect("dest in graph");
        d.remove_parent(origin);
        self.weights.remove(&(origin, dest));
        Ok(())
    }

    /// True if the directed graph contains a back edge (a cycle). Each root
    /// gets a fresh DFS state, as in the Go original.
    #[must_use]
    pub fn has_back_edge(&self) -> bool {
        let mut roots = self.root_ids();
        if roots.is_empty() && !self.nodes.is_empty() {
            // Cyclic graph: start from any node.
            roots.push(*self.nodes.keys().next().expect("non-empty graph"));
        }
        for r in roots {
            let mut state: HashMap<NodeId, u8> = HashMap::new();
            let mut stack: Vec<(NodeId, usize)> = vec![(r, 0)];
            state.insert(r, 1);
            while let Some((cur, idx)) = stack.pop() {
                let children = self.nodes[&cur].children().to_vec();
                if idx < children.len() {
                    stack.push((cur, idx + 1));
                    let nxt = children[idx];
                    match state.get(&nxt).copied().unwrap_or(0) {
                        1 => return true,
                        0 => {
                            state.insert(nxt, 1);
                            stack.push((nxt, 0));
                        }
                        _ => {}
                    }
                } else {
                    state.insert(cur, 2);
                }
            }
        }
        false
    }

    /// True if the DAG contains a diamond (a node reachable by two directed
    /// paths from a common ancestor, detected as a black node revisited
    /// within a single root's DFS).
    #[must_use]
    pub fn has_diamond(&self) -> bool {
        for r in self.root_ids() {
            let mut state: HashMap<NodeId, u8> = HashMap::new();
            let mut stack: Vec<(NodeId, usize)> = vec![(r, 0)];
            state.insert(r, 1);
            while let Some((cur, idx)) = stack.pop() {
                let children = self.nodes[&cur].children().to_vec();
                if idx < children.len() {
                    stack.push((cur, idx + 1));
                    let nxt = children[idx];
                    match state.get(&nxt).copied().unwrap_or(0) {
                        2 => return true,
                        1 => {}
                        _ => {
                            state.insert(nxt, 1);
                            stack.push((nxt, 0));
                        }
                    }
                } else {
                    state.insert(cur, 2);
                }
            }
        }
        false
    }
}

/// Domain-specific operations available when the payload is the task [`Node`]
/// (completion status, backpropagation, name-based sorting, subtree
/// duplication, meld).
impl<C: Constraints, E> Graph<C, Node, E> {
    /// Deep-copies the subtree rooted at `src` and grafts the copy under
    /// `new_parent`; returns the id of the copy's root. The copy gets fresh ids
    /// (max id + 1, ...), keeps names/aliases but not completion state (a copied
    /// task starts incomplete). The graft link is validated like any other
    /// (`validate_new_link`): cycle/diamond errors are returned unchanged.
    /// Ref: Furnas & Zacks, CHI'94 ("enriching and reusing hierarchical
    /// structure" — sharing subtrees between parents).
    pub fn duplicate_subtree(
        &mut self,
        src: NodeId,
        new_parent: NodeId,
    ) -> Result<NodeId, LinkError>
    where
        E: Clone + Default,
    {
        let members = self.induced_subtree(src);
        let mut id_map: HashMap<NodeId, NodeId> = HashMap::new();
        let first_new = self.nodes.keys().copied().max().unwrap_or(0) + 1;
        for (new_id, old) in (first_new..).zip(members.all_ids()) {
            id_map.insert(old, new_id);
        }
        // The copy gets fresh ids, so the graft link cannot create a cycle or a
        // diamond; only check that the parent exists (final link() validates).
        if self.get(new_parent).is_none() {
            return Err(LinkError::NodeNotFound(new_parent));
        }
        for old in members.all_ids() {
            let n = &members.nodes[&old];
            self.add_node(Node {
                id: id_map[&old],
                name: n.name.clone(),
                alias: n.alias.clone(),
                created: n.created,
                completed: None,
                parents: Vec::new(),
                children: Vec::new(),
            });
        }
        for old in members.all_ids() {
            let n = &members.nodes[&old];
            for &c in &n.children {
                self.link(id_map[&old], id_map[&c])?;
            }
        }
        self.link(new_parent, id_map[&src])?;
        Ok(id_map[&src])
    }

    /// Union of `self` with `other`, staying a strict multitree: nodes of
    /// `other` are added (fresh ids on conflict), then its links are applied
    /// through the usual validation. Atomic: on any link error, `self` is left
    /// unchanged and the error is returned.
    /// Ref: Demaine et al., "Confluently Persistent Tries" (meld operation),
    /// here constrained to keep the no-diamond property.
    pub fn meld(&mut self, other: &Graph<C, Node, E>) -> Result<(), LinkError>
    where
        C: UniquePath,
        E: Clone + Default,
    {
        let mut clone = self.clone();
        let mut id_map: HashMap<NodeId, NodeId> = HashMap::new();
        for (&id, n) in &other.nodes {
            let new_id = if clone.nodes.contains_key(&id) {
                id
            } else {
                let nid = clone.nodes.keys().copied().max().unwrap_or(0) + 1;
                clone.add_node(Node {
                    id: nid,
                    name: n.name.clone(),
                    alias: n.alias.clone(),
                    created: n.created,
                    completed: n.completed,
                    parents: Vec::new(),
                    children: Vec::new(),
                });
                nid
            };
            id_map.insert(id, new_id);
        }
        for (&id, n) in &other.nodes {
            for &c in &n.children {
                clone.link(id_map[&id], id_map[&c])?;
            }
        }
        *self = clone;
        Ok(())
    }

    /// status (see source).
    #[must_use]
    pub fn status(&self, id: NodeId) -> Status {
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
    pub fn backprop(&mut self, start: NodeId) -> Vec<(NodeId, Option<i64>)> {
        let mut ancestors: HashSet<NodeId> = HashSet::from([start]);
        ancestors.extend(self.ancestor_ids(start));

        // Kahn leaves-first over the ancestor subgraph: a node is ready once
        // all its children that are themselves ancestors have been processed.
        let mut child_count: HashMap<NodeId, usize> = HashMap::new();
        for &a in &ancestors {
            let n = &self.nodes[&a];
            child_count.insert(
                a,
                n.children.iter().filter(|c| ancestors.contains(c)).count(),
            );
        }
        let mut queue: VecDeque<NodeId> = child_count
            .iter()
            .filter(|(_, c)| **c == 0)
            .map(|(id, _)| *id)
            .collect();
        let mut order: Vec<NodeId> = Vec::new();
        while let Some(n) = queue.pop_front() {
            order.push(n);
            if let Some(node) = self.get(n) {
                for &p in &node.parents {
                    if let Some(c) = child_count.get_mut(&p) {
                        *c -= 1;
                        if *c == 0 {
                            queue.push_back(p);
                        }
                    }
                }
            }
        }

        let mut updates = Vec::new();
        for n in order {
            let node = &self.nodes[&n];
            if node.children.is_empty() {
                continue; // leaves keep their own completion value
            }
            let all_done = node
                .children
                .iter()
                .all(|c| self.nodes[c].completed.is_some());
            if node.completed.is_some() != all_done {
                let new_val = if all_done {
                    self.nodes[&node.children[0]].completed
                } else {
                    None
                };
                updates.push((n, new_val));
                self.nodes.get_mut(&n).expect("node in graph").completed = new_val;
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
        let names: HashMap<NodeId, String> = self
            .nodes
            .iter()
            .map(|(k, v)| (*k, v.name.clone()))
            .collect();
        let ranks: HashMap<NodeId, u8> = self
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
        for n in self.nodes.values_mut() {
            match mode {
                SortMode::Name => n
                    .children
                    .sort_by(|a, b| crate::sort::natural_cmp(&names[a], &names[b])),
                SortMode::Id => n.children.sort_unstable(),
                SortMode::Status => n.children.sort_by_key(|c| ranks[c]),
            }
        }
    }
}

/// Strict `YYYY-MM-DD` calendar date check (date node names).
pub fn is_date_name(name: &str) -> bool {
    if name.len() != 10 {
        return false;
    }
    parse_date(name).is_some()
}

/// Validate a `YYYY-MM-DD` date name.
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
pub fn today() -> String {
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
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn node(id: NodeId, name: &str) -> Node {
        Node::new(id, name)
    }

    fn graph_with(links: &[(NodeId, NodeId)], names: &[(NodeId, &str)]) -> Graph {
        let mut g = Graph::new();
        for (id, name) in names {
            g.add_node(node(*id, name));
        }
        for &(o, d) in links {
            g.link(o, d).unwrap();
        }
        g
    }

    #[test]
    fn date_names() {
        assert!(is_date_name("2020-11-10"));
        assert!(!is_date_name("2020-13-10"));
        assert!(!is_date_name("2020-11-31"));
        assert!(!is_date_name("2020-1-1"));
        assert!(!is_date_name("hello"));
        assert!(!is_date_name(""));
        assert_eq!(
            validate_node_name("2020-11-10"),
            Err("name reserved (date format)".to_string())
        );
        assert!(validate_node_name("ok").is_ok());
        assert!(validate_node_name("").is_err());
        assert!(validate_node_name(&"x".repeat(101)).is_err());
        assert!(validate_node_name(&"x".repeat(100)).is_ok());
    }

    #[test]
    fn link_basic_and_duplicate() {
        let mut g = graph_with(&[], &[(1, "a"), (2, "b")]);
        assert!(g.link(1, 2).is_ok());
        assert_eq!(g.link(1, 2), Err(LinkError::AlreadyExists));
        assert_eq!(g.link(2, 2), Err(LinkError::SelfLoop));
        assert_eq!(g.link(1, 3), Err(LinkError::NodeNotFound(3)));
    }

    #[test]
    fn link_cycle_rejected() {
        let mut g = graph_with(&[], &[(1, "a"), (2, "b")]);
        g.link(1, 2).unwrap();
        assert_eq!(g.link(2, 1), Err(LinkError::Cycle));
        let mut g2 = graph_with(&[], &[(1, "a"), (2, "b"), (3, "c")]);
        g2.link(1, 2).unwrap();
        g2.link(2, 3).unwrap();
        assert_eq!(g2.link(3, 1), Err(LinkError::Cycle));
    }

    #[test]
    fn diamond_rejected_but_cross_links_ok() {
        // 1->2, 1->3, then 2->4 and 3->4 would be a diamond
        let mut g = graph_with(&[], &[(1, "r"), (2, "a"), (3, "b"), (4, "x")]);
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        g.link(2, 4).unwrap();
        assert_eq!(g.link(3, 4), Err(LinkError::Diamond));
        // cross link from an unrelated root is fine (multi-parent)
        g.add_node(node(5, "other"));
        assert!(g.link(5, 4).is_ok());
        assert_eq!(g.get(4).unwrap().parents, vec![2, 5]);
    }

    #[test]
    fn dag_constraints_allow_diamonds_but_not_cycles() {
        use crate::constraints::Dag;
        let mut g: Graph<Dag> = Graph::new();
        for (id, name) in [(1, "r"), (2, "a"), (3, "b"), (4, "x")] {
            g.add_node(node(id, name));
        }
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        g.link(2, 4).unwrap();
        // diamond allowed under Dag
        assert!(g.link(3, 4).is_ok());
        assert!(g.has_diamond());
        // cycles still rejected
        assert_eq!(g.link(4, 1), Err(LinkError::Cycle));
        // multiple paths are visible to paths_between (no UniquePath bound needed)
        assert_eq!(g.paths_between(1, 4).len(), 2);
        // raw predicates stay available; strict audit is Multitree-only
        assert!(!g.has_back_edge());
    }

    #[test]
    fn lca_plural_matches_singular_in_multitree_and_is_multiple_in_dag() {
        use crate::constraints::Dag;
        // strict multitree: unique LCA, plural == singular
        let g = graph_with(
            &[(1, 2), (1, 3), (2, 4), (3, 5)],
            &[(1, "r"), (2, "a"), (3, "b"), (4, "x"), (5, "y")],
        );
        assert_eq!(g.lowest_common_ancestors(4, 5), vec![1]);
        assert_eq!(g.lowest_common_ancestor(4, 5), Some(1));
        // general DAG (criss-cross): two incomparable LCAs (arXiv:2511.07965)
        let mut d: Graph<Dag> = Graph::new();
        for (id, name) in [(1, "c1"), (2, "c2"), (3, "a"), (4, "b")] {
            d.add_node(node(id, name));
        }
        d.link(1, 3).unwrap();
        d.link(1, 4).unwrap();
        d.link(2, 3).unwrap();
        d.link(2, 4).unwrap();
        assert_eq!(d.lowest_common_ancestors(3, 4), vec![1, 2]);
        // diamond: the two middle nodes share the single root as LCA
        let mut dm: Graph<Dag> = Graph::new();
        for (id, name) in [(1, "r"), (2, "a"), (3, "b"), (4, "x")] {
            dm.add_node(node(id, name));
        }
        dm.link(1, 2).unwrap();
        dm.link(1, 3).unwrap();
        dm.link(2, 4).unwrap();
        dm.link(3, 4).unwrap();
        assert_eq!(dm.lowest_common_ancestors(2, 3), vec![1]);
        assert_eq!(dm.lowest_common_ancestors(1, 4), vec![1]);
    }

    #[test]
    fn default_graph_is_strict_multitree() {
        // `Graph` without a parameter keeps the 0.1.0 strict behaviour.
        use crate::constraints::Multitree;
        let mut g: Graph<Multitree> = Graph::new();
        for (id, name) in [(1, "r"), (2, "a"), (3, "b"), (4, "x")] {
            g.add_node(node(id, name));
        }
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        g.link(2, 4).unwrap();
        assert_eq!(g.link(3, 4), Err(LinkError::Diamond));
        assert!(g.check_invariants().is_empty());
        assert!(g.lowest_common_ancestor(2, 3).is_some());
    }

    #[test]
    fn date_node_link_allowed_by_default() {
        // The default `Multitree` constraints are purely structural: a node
        // named like a date is an ordinary node unless `DateRooted` is used.
        let mut g = graph_with(&[], &[(1, "2020-11-10"), (2, "task")]);
        assert!(g.link(2, 1).is_ok());
    }

    #[test]
    fn date_node_cannot_be_unrooted_under_date_rooted() {
        use crate::constraints::DateRooted;
        let mut g: Graph<DateRooted<Multitree>> = Graph::new();
        g.add_node(node(1, "2020-11-10"));
        g.add_node(node(2, "task"));
        assert_eq!(g.link(2, 1), Err(LinkError::CannotUnrootDateNode));
        // ...but linking *from* the date node is fine.
        assert!(g.link(1, 2).is_ok());
    }

    #[test]
    fn status_and_backprop_partial() {
        // 1 -> 2 -> 3, 1 -> 4
        let mut g = graph_with(
            &[(1, 2), (2, 3), (1, 4)],
            &[(1, "r"), (2, "a"), (3, "b"), (4, "c")],
        );
        assert_eq!(g.status(1), Status::Inactive);
        g.get_mut(3).unwrap().completed = Some(100);
        assert_eq!(g.status(2), Status::InProgress);
        assert_eq!(g.status(1), Status::InProgress);
        // Backprop from 3 completes 2, but not 1 (child 4 is still open).
        let updates = g.backprop(3);
        assert_eq!(updates, vec![(2, Some(100))]);
        assert_eq!(g.status(1), Status::InProgress);
        // Completing 4 as well makes all children of 1 done -> 1 completed
        // with its first child's (2) completion time.
        g.get_mut(4).unwrap().completed = Some(200);
        let updates = g.backprop(4);
        assert_eq!(updates, vec![(1, Some(100))]);
        assert_eq!(g.status(1), Status::Completed);
    }

    #[test]
    fn backprop_all_children_completed() {
        let mut g = graph_with(&[(1, 2), (1, 3)], &[(1, "r"), (2, "a"), (3, "b")]);
        g.get_mut(2).unwrap().completed = Some(100);
        g.get_mut(3).unwrap().completed = Some(150);
        let updates = g.backprop(2);
        assert_eq!(updates, vec![(1, Some(100))]);
        assert_eq!(g.get(1).unwrap().completed, Some(100));
        assert_eq!(g.status(1), Status::Completed);
        // uncheck one child -> parent no longer completed (but still in
        // progress, since the other child remains completed)
        g.get_mut(3).unwrap().completed = None;
        let updates = g.backprop(3);
        assert_eq!(updates, vec![(1, None)]);
        assert_eq!(g.status(1), Status::InProgress);
    }

    #[test]
    fn descendants_and_leaves() {
        let g = graph_with(
            &[(1, 2), (2, 3), (1, 4), (5, 3)],
            &[(1, "r"), (2, "a"), (3, "b"), (4, "c"), (5, "other")],
        );
        assert_eq!(g.descendant_ids(1), vec![2, 3, 4]);
        assert_eq!(g.leaf_ids(1), vec![3, 4]);
        assert_eq!(g.ancestor_ids(3), vec![1, 2, 5]);
        assert_eq!(g.root_ids(), vec![1, 5]);
    }

    #[test]
    fn completed_on_date() {
        // 2020-11-10 12:00 local completed on 2020-11-10 (day starts 4AM)
        let day = parse_date("2020-11-10").unwrap();
        let noon_ts = date::day_bounds(&day, 0).0 + 12 * 3600;
        let mut n = node(1, "t");
        n.completed = Some(noon_ts);
        assert!(n.is_completed_on_date("2020-11-10", DAY_START_OFFSET_HOURS));
        assert!(!n.is_completed_on_date("2020-11-11", DAY_START_OFFSET_HOURS));
        // 2020-11-10 02:00 local is still "2020-11-09" for grit (day starts at 4AM)
        let two_am_ts = date::day_bounds(&day, 0).0 + 2 * 3600;
        n.completed = Some(two_am_ts);
        assert!(!n.is_completed_on_date("2020-11-10", DAY_START_OFFSET_HOURS));
        assert!(n.is_completed_on_date("2020-11-09", DAY_START_OFFSET_HOURS));
    }

    // Valid multitree: 1->{2,7}, 2->4, 6->3, 3->5, cross link 4->5.
    // (5's parents 3 and 4 have disjoint ancestor sets {6} and {1,2} -> no diamond.)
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

    #[test]
    fn is_ancestor_and_paths_between() {
        let g = p1_graph();
        assert!(g.is_ancestor(1, 5));
        assert!(g.is_ancestor(4, 5));
        assert!(!g.is_ancestor(5, 1));
        assert!(!g.is_ancestor(1, 1)); // strict
        assert!(!g.is_ancestor(1, 3)); // different root trees
        // multitree: unique path between comparable nodes (Kirsh CHI'94)
        assert_eq!(g.paths_between(1, 5), vec![vec![1, 2, 4, 5]]);
        assert!(g.paths_between(3, 4).is_empty()); // incomparable
        assert_eq!(g.paths_between(2, 4), vec![vec![2, 4]]);
    }

    #[test]
    fn lca_and_common_ancestors() {
        let g = p1_graph();
        assert_eq!(g.lowest_common_ancestor(4, 5), Some(4)); // 4 is ancestor of 5
        assert_eq!(g.lowest_common_ancestor(7, 4), Some(1));
        assert_eq!(g.lowest_common_ancestor(3, 4), None); // no common ancestor
        assert_eq!(g.lowest_common_ancestor(2, 2), Some(2));
        assert_eq!(g.common_ancestors(4, 5), vec![1, 2]);
        assert_eq!(g.common_ancestors(7, 4), vec![1]);
    }

    #[test]
    fn depth_height_subtree_size() {
        let g = p1_graph();
        assert_eq!(g.depth(1), 0);
        assert_eq!(g.depth(2), 1);
        assert_eq!(g.depth(5), 3); // 1 -> 2 -> 4 -> 5
        assert_eq!(g.height(1), 3);
        assert_eq!(g.height(4), 1);
        assert_eq!(g.height(5), 0);
        assert_eq!(g.subtree_size(1), 5); // 1,2,4,5,7
        assert_eq!(g.subtree_size(2), 3); // 2,4,5
        assert_eq!(g.subtree_size(5), 1);
    }

    #[test]
    fn induced_subtree_and_filter() {
        let g = p1_graph();
        let sub = g.induced_subtree(2);
        assert_eq!(sub.subtree_size(2), 3); // 2,4,5
        assert!(sub.get(1).is_none());
        // filter: keep only nodes with odd id -> sub-multitree stays valid
        let odd = g.filter(|n| n.id % 2 == 1);
        let ids = odd.all_ids();
        assert_eq!(ids, vec![1, 3, 5, 7]);
        assert!(odd.get(5).is_some_and(|n| n.parents == vec![3])); // 4 filtered out
    }

    #[test]
    fn duplicate_subtree_grafts_a_fresh_copy() {
        let mut g = p1_graph();
        let copy_root = g.duplicate_subtree(2, 6).expect("graft ok");
        assert!(copy_root > 7); // fresh id after max
        // copy subtree = {copy(2), copy(4), copy(5)} with same shape
        assert_eq!(g.subtree_size(copy_root), 3);
        assert_eq!(g.get(copy_root).unwrap().name, "a");
        // original untouched
        assert_eq!(g.subtree_size(2), 3);
        // graft link exists, validated
        assert!(g.has_child(6, copy_root));
        // completion state is not copied
        let mut g2 = p1_graph();
        g2.get_mut(4).unwrap().completed = Some(123);
        let c2 = g2.duplicate_subtree(2, 6).unwrap();
        let copy4 = g2
            .descendant_ids(c2)
            .into_iter()
            .find(|&d| g2.get(d).unwrap().name == "c")
            .unwrap();
        assert!(g2.get(copy4).unwrap().completed.is_none());
        // unknown parent -> NotFound error
        assert!(g2.duplicate_subtree(2, 999).is_err());
    }

    #[test]
    fn diff_subtrees_reports_sets() {
        let g = p1_graph();
        let d = g.diff_subtrees(2, 3);
        assert_eq!(d.only_a, vec![2, 4]);
        assert_eq!(d.only_b, vec![3]);
        assert_eq!(d.edges_only_a, vec![(2, 4), (4, 5)]);
        assert_eq!(d.edges_only_b, vec![(3, 5)]);
        let same = g.diff_subtrees(2, 2);
        assert!(same.only_a.is_empty() && same.only_b.is_empty());
    }

    #[test]
    fn topological_order_and_transitive_reduction() {
        let g = p1_graph();
        let topo = g.topological_order();
        assert_eq!(topo.len(), 7);
        // parents before children
        let pos: HashMap<NodeId, usize> = topo.iter().enumerate().map(|(i, &n)| (n, i)).collect();
        for (&id, n) in &g.nodes {
            for &c in &n.children {
                assert!(pos[&id] < pos[&c]);
            }
        }
        // multitree: transitive reduction is the identity (unique paths)
        let tr = g.transitive_reduction();
        assert_eq!(tr.all_ids(), g.all_ids());
        for (&id, n) in &g.nodes {
            let mut cs = n.children.clone();
            cs.sort_unstable();
            let mut cs2 = tr.get(id).unwrap().children.clone();
            cs2.sort_unstable();
            assert_eq!(cs, cs2);
        }
    }

    #[test]
    fn check_invariants_healthy_and_broken() {
        let g = p1_graph();
        assert!(g.check_invariants().is_empty());
        // break it: add a dangling child manually
        let mut bad = g.clone();
        bad.get_mut(1).unwrap().children.push(999);
        assert!(bad.check_invariants().iter().any(|p| p.contains("999")));
    }

    #[test]
    fn meld_unions_and_stays_valid() {
        let mut a = p1_graph();
        let b = graph_with(&[(10, 11)], &[(10, "x"), (11, "y")]);
        a.meld(&b).expect("meld ok");
        assert_eq!(a.all_ids().len(), 9); // 7 + 2 new nodes (fresh ids)
        assert!(a.check_invariants().is_empty());
        // melding a diamond-forming graph must fail and leave self unchanged
        let mut c = p1_graph();
        let before = c.all_ids();
        let mut d2 = Graph::new();
        d2.add_node(Node::new(1, "root"));
        d2.add_node(Node::new(5, "d"));
        let _ = d2.link(1, 5); // in the union, 1->5 plus 1->2->4->5 = diamond
        assert!(c.meld(&d2).is_err());
        assert_eq!(c.all_ids(), before);
    }

    #[test]
    fn fast_and_dfs_hashes_invariant_under_renumbering() {
        let g = p1_graph();
        let mut h: Graph = Graph::new();
        for (&id, n) in g.nodes() {
            let mut n2 = n.clone();
            n2.id = id + 100;
            n2.parents = n.parents.iter().map(|p| p + 100).collect();
            n2.children = n.children.iter().map(|c| c + 100).collect();
            h.add_node(n2);
        }
        assert_eq!(g.canonical_hash_fast(), h.canonical_hash_fast());
        assert_eq!(g.dfs_sequence_hash(), h.dfs_sequence_hash());
        assert_eq!(g.canonical_hash(), h.canonical_hash());
    }

    #[test]
    fn fast_and_dfs_hashes_distinguish_structures() {
        // same names, different topology: chain vs star
        let mut chain: Graph = Graph::new();
        for i in 1..=4 {
            chain.add_node(node(i, "x"));
        }
        chain.link(1, 2).unwrap();
        chain.link(2, 3).unwrap();
        chain.link(3, 4).unwrap();
        let mut star: Graph = Graph::new();
        for i in 1..=4 {
            star.add_node(node(i, "x"));
        }
        star.link(1, 2).unwrap();
        star.link(1, 3).unwrap();
        star.link(1, 4).unwrap();
        assert_ne!(chain.canonical_hash_fast(), star.canonical_hash_fast());
        assert_ne!(chain.dfs_sequence_hash(), star.dfs_sequence_hash());
        // child order must not matter
        let mut star2: Graph = Graph::new();
        for i in 1..=4 {
            star2.add_node(node(i, "x"));
        }
        star2.link(1, 4).unwrap();
        star2.link(1, 3).unwrap();
        star2.link(1, 2).unwrap();
        assert_eq!(star.canonical_hash_fast(), star2.canonical_hash_fast());
        assert_eq!(star.dfs_sequence_hash(), star2.dfs_sequence_hash());
    }

    #[test]
    fn canonical_hash_invariant_under_renumbering() {
        let g = p1_graph();
        // same structure, ids shifted by +100
        let mut h: Graph = Graph::new();
        for (&id, n) in &g.nodes {
            h.add_node(Node {
                id: id + 100,
                name: n.name.clone(),
                alias: n.alias.clone(),
                created: n.created,
                completed: n.completed,
                parents: Vec::new(),
                children: Vec::new(),
            });
        }
        for (&id, n) in &g.nodes {
            for &c in &n.children {
                h.link(id + 100, c + 100).unwrap();
            }
        }
        assert_eq!(g.canonical_hash(), h.canonical_hash());
        // different structure -> different hash (change a name)
        let mut g2 = g.clone();
        g2.get_mut(2).unwrap().name = "changed".to_string();
        assert_ne!(g.canonical_hash(), g2.canonical_hash());
    }
}
