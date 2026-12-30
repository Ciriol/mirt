//! Internal traversal cores shared by `model`, `centrality` and
//! `dominators` (MR-6a/6b, backlog note 119 finding G2; P6 dedup, lot 20
//! audit-generalization constats 2 and 3).
//!
//! Private to the crate — not part of the public API. Only the loops that
//! were byte-for-byte the same pattern are mutualized here:
//!
//! - [`Graph::bfs_reachable_set`] replaces the inline collect loops of
//!   `descendant_ids`, `ancestor_ids` and `try_rebuild_closure`;
//! - [`Graph::bfs_distances`] replaces the inline distance loops of
//!   `centrality`'s `ancestor_distances` and its naive test references;
//! - [`Graph::indeg_map`] / [`Graph::depth_map`] (MR-6b) replace the inline
//!   constructions of `topological_order`, `depth`,
//!   `topological_generations` and `lexicographical_topological_sort`;
//! - [`Graph::kahn_order`] (P6, constat 2) is the Kahn + min-heap skeleton
//!   shared by `topological_order` and `lexicographical_topological_sort`;
//! - [`Graph::dfs3`] (P6, constat 3) is the iterative 3-color DFS core shared
//!   by `find_cycle`, `find_diamond` and the post-order DFS of
//!   `dominators::immediate_dominators`.
//!
//! Loops with genuinely different semantics are intentionally NOT
//! mutualized (a comment at each call site says why): `reachable` (early
//! exit on a hot validation path), `lowest_common_ancestor` (early exit at
//! pop time on a target set), `accumulate_from` (Brandes sigma/preds),
//! `compact_ids` (ordered multi-start BFS), `all_topological_sorts`
//! (backtracking with its own in-degree variant) and `height` (memoized
//! post-order with its own cycle guard).

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};

use crate::constraints::Constraints;
use crate::index::IndexType;
use crate::model::{Graph, NodeData};

/// Traversal direction for the adjacency-based BFS helpers (chantier A2,
/// note 126): the helpers read `Graph::adj`, so the historical
/// `neighbors: Fn(&N) -> &[Ix]` closures collapse into this flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dir {
    /// Follow child links (outgoing edges).
    Out,
    /// Follow parent links (incoming edges).
    In,
}

impl Dir {
    /// The adjacency slice of `id` in this direction (empty for an unknown
    /// id — same never-panic contract as [`Graph::children`]).
    fn slice<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
        self,
        g: &Graph<C, N, E, Ix>,
        id: Ix,
    ) -> &[Ix] {
        match self {
            Dir::Out => g.children(id),
            Dir::In => g.parents(id),
        }
    }
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Set of node ids reachable from `start` by repeatedly following the
    /// `dir` adjacency, **excluding `start` itself**.
    ///
    /// Contract preserved from the historical inline loops: a dangling id
    /// (no node) discovered as a neighbor is included in the result but
    /// never expanded.
    pub(crate) fn bfs_reachable_set(&self, start: Ix, dir: Dir) -> HashSet<Ix> {
        let mut seen = HashSet::from([start]);
        let mut out = HashSet::new();
        let mut queue = VecDeque::from([start]);
        while let Some(cur) = queue.pop_front() {
            for &next in dir.slice(self, cur) {
                if seen.insert(next) {
                    out.insert(next);
                    queue.push_back(next);
                }
            }
        }
        out
    }

    /// Distances from `start` following the `dir` adjacency, **including
    /// `start` at distance 0**. Same dangling-id contract as
    /// [`Graph::bfs_reachable_set`].
    pub(crate) fn bfs_distances(&self, start: Ix, dir: Dir) -> HashMap<Ix, usize> {
        let mut dist: HashMap<Ix, usize> = HashMap::new();
        let mut queue: VecDeque<Ix> = VecDeque::new();
        dist.insert(start, 0);
        queue.push_back(start);
        while let Some(cur) = queue.pop_front() {
            let Some(&dcur) = dist.get(&cur) else {
                continue;
            };
            for &next in dir.slice(self, cur) {
                if let std::collections::hash_map::Entry::Vacant(e) = dist.entry(next) {
                    e.insert(dcur + 1);
                    queue.push_back(next);
                }
            }
        }
        dist
    }

    /// In-degree map over all node ids: `indeg[n]` = number of parent
    /// backlinks of `n` (dangling parents counted; a missing node maps to
    /// 0 via an empty adjacency slice). MR-6b (note 119 G1): mutualizes the
    /// construction duplicated verbatim in `topological_order`, `depth`,
    /// `topological_generations` and `lexicographical_topological_sort`.
    /// Iteration uses `nodes().keys()` — the exact same order as the
    /// historical inline constructions. `all_topological_sorts` keeps its
    /// own variant (existing parents only) on purpose.
    pub(crate) fn indeg_map(&self) -> HashMap<Ix, usize> {
        let mut indeg: HashMap<Ix, usize> = HashMap::new();
        for &n in self.nodes().keys() {
            indeg.insert(n, self.parents(n).len());
        }
        indeg
    }

    /// Longest-path depth of every discovered child node, computed with
    /// Kahn's algorithm over [`Graph::indeg_map`] — the loop historically
    /// duplicated verbatim in `depth` and `topological_generations`.
    /// Roots and cycle nodes get **no entry** (callers use `unwrap_or(0)` /
    /// `contains_key`, as historically); dangling children can receive an
    /// entry (callers filter them).
    pub(crate) fn depth_map(&self) -> HashMap<Ix, usize> {
        let mut depth: HashMap<Ix, usize> = HashMap::new();
        let mut indeg: HashMap<Ix, usize> = self.indeg_map();
        let mut queue: VecDeque<Ix> = indeg
            .iter()
            .filter(|(_, d)| **d == 0)
            .map(|(&n, _)| n)
            .collect();
        for &n in &queue {
            indeg.remove(&n);
        }
        while let Some(n) = queue.pop_front() {
            let d = depth.get(&n).copied().unwrap_or(0);
            for &c in self.children(n) {
                let nd = d + 1;
                depth
                    .entry(c)
                    .and_modify(|e| *e = (*e).max(nd))
                    .or_insert(nd);
                // None: already queued or processed — never re-queued
                let ready = match indeg.get_mut(&c) {
                    Some(e) => {
                        // saturating: an incoherent graph may list more
                        // child-edges than parent backlinks — never underflow
                        *e = e.saturating_sub(1);
                        *e == 0
                    }
                    None => false,
                };
                if ready {
                    indeg.remove(&c);
                    queue.push_back(c);
                }
            }
        }
        depth
    }

    /// Kahn's algorithm with a min-heap keyed by `key(id, node)` — the
    /// skeleton shared by [`Graph::topological_order`] (`key = id`, ties
    /// broken by ascending id) and
    /// [`Graph::lexicographical_topological_sort`] (`key` from the payload).
    /// O((V + E) log V).
    ///
    /// The indeg map itself carries the traversal state: a node is removed
    /// from the map when it is queued (seed or indegree reaching 0), so each
    /// node is queued at most once and the loop always terminates — no
    /// separate `done` set is needed. Nodes still in the map at the end are
    /// exactly the cycle nodes Kahn cannot emit: they are appended sorted by
    /// (key, id), so the result always contains every node exactly once.
    /// The heap element is `(Reverse<K>, Ix)`: smallest key first, and on a
    /// key tie the **largest** id (max-heap tuple order) — the historical
    /// tie-break of `lexicographical_topological_sort`, preserved as-is.
    pub(crate) fn kahn_order<K: Ord>(&self, key: impl Fn(Ix, &N) -> K) -> Vec<Ix> {
        // The indeg map itself carries the traversal state: a node is absent
        // from the map once queued (seeds are never inserted, a node whose
        // indegree reaches 0 is removed), so each node is queued at most
        // once and the loop always terminates — no separate `done` set is
        // needed. Nodes still in the map at the end are exactly the cycle
        // nodes Kahn cannot emit.
        //
        // The indeg map is built in the SAME single pass over `self.nodes()`
        // that seeds the heap: the node payload is in hand there, so the
        // `key(n, node)` computation costs no extra hash lookup (unlike
        // `indeg_map()` + a separate seed loop, which would look each seed up
        // twice). Seeds (indegree 0) go straight to the heap and never enter
        // `indeg` — identical to removing them right after seeding.
        let mut indeg: HashMap<Ix, usize> = HashMap::with_capacity(self.nodes().len());
        let mut heap: BinaryHeap<(Reverse<K>, Ix)> = BinaryHeap::new();
        for (&n, node) in self.nodes() {
            // Chantier A2 (note 126): indegree read from `Graph::adj`.
            let d = self.parents(n).len();
            if d == 0 {
                heap.push((Reverse(key(n, node)), n));
            } else {
                indeg.insert(n, d);
            }
        }
        let mut out = Vec::with_capacity(self.nodes().len());
        while let Some((_, n)) = heap.pop() {
            out.push(n);
            for &c in self.children(n) {
                // Vacant: already queued or emitted — never re-queued, so
                // an incoherent graph cannot loop forever (OOM guard).
                // Occupied: saturating decrement — an incoherent/imported
                // graph may have a child whose parents list does not
                // backlink; never underflow.
                let ready = match indeg.entry(c) {
                    std::collections::hash_map::Entry::Occupied(mut e) => {
                        let v = e.get_mut();
                        *v = v.saturating_sub(1);
                        if *v == 0 {
                            e.remove();
                            true
                        } else {
                            false
                        }
                    }
                    std::collections::hash_map::Entry::Vacant(_) => false,
                };
                if ready && let Some(child) = self.get(c) {
                    heap.push((Reverse(key(c, child)), c));
                }
            }
        }
        // Nodes still in the map are inside a cycle (unreached by Kahn):
        // appended so that every node appears exactly once in the result,
        // sorted by (key, id). Skipped entirely when the map is empty (valid
        // acyclic graph).
        if !indeg.is_empty() {
            let mut rest: Vec<Ix> = indeg.keys().copied().collect();
            rest.sort_by_key(|&n| self.get(n).map(|node| key(n, node)));
            out.extend(rest);
        }
        out
    }

    /// Generic iterative 3-color DFS (white = unseen, gray = on the current
    /// stack, black = finished) over `starts`, in order — the core shared by
    /// `find_cycle`, `find_diamond` (model.rs) and the post-order DFS of
    /// `dominators::immediate_dominators`.
    ///
    /// - `fresh_state_per_start`: when `true` the color map is cleared before
    ///   each start (per-root DFS, `find_diamond`); when `false` it is shared
    ///   across starts and an already-colored start is skipped (`find_cycle`,
    ///   `immediate_dominators`).
    /// - `children_of(id)`: adjacency list of `id`, or `None` for a dangling
    ///   id (no node) — never expanded; `on_dangling(id)` then decides the
    ///   color assigned to it (`Some(2)` = finished, `None` = left as-is).
    /// - `on_back_edge(start, cur, v)`: `v` is gray (on the current stack) —
    ///   a cycle witness; return `Some(r)` to stop the whole traversal with
    ///   `r`.
    /// - `on_black_revisit(start, cur, v)`: `v` is black (finished) — within a
    ///   single start's DFS this means a second path from `start` to `v` (a
    ///   diamond witness); return `Some(r)` to stop with `r`.
    /// - `on_finish(id)`: called when a node's adjacency is exhausted, just
    ///   before it is marked black (post-order hook).
    ///
    /// Returns the first `Some(r)` produced by a callback, or `None` when the
    /// traversal completes. Never panics on incoherent input: a dangling id
    /// is simply not expanded.
    // The callbacks ARE the generalization: one core, per-site semantics.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn dfs3<R>(
        &self,
        starts: &[Ix],
        fresh_state_per_start: bool,
        children_of: impl Fn(Ix) -> Option<Vec<Ix>>,
        on_dangling: impl Fn(Ix) -> Option<u8>,
        mut on_back_edge: impl FnMut(Ix, Ix, Ix) -> Option<R>,
        mut on_black_revisit: impl FnMut(Ix, Ix, Ix) -> Option<R>,
        mut on_finish: impl FnMut(Ix),
    ) -> Option<R> {
        let mut state: HashMap<Ix, u8> = HashMap::new();
        for &r in starts {
            if fresh_state_per_start {
                state.clear();
            } else if state.get(&r).copied().unwrap_or(0) != 0 {
                continue;
            }
            let mut stack: Vec<(Ix, usize)> = vec![(r, 0)];
            state.insert(r, 1);
            while let Some((cur, idx)) = stack.pop() {
                let Some(children) = children_of(cur) else {
                    // Dangling id: never expanded; the caller decides its
                    // color (find_cycle marks it finished so a later edge to
                    // it is not misread as a back edge; find_diamond leaves
                    // it gray so such an edge is a skip, not a diamond).
                    if let Some(s) = on_dangling(cur) {
                        state.insert(cur, s);
                    }
                    continue;
                };
                if idx < children.len() {
                    stack.push((cur, idx + 1));
                    let nxt = children[idx];
                    match state.get(&nxt).copied().unwrap_or(0) {
                        0 => {
                            state.insert(nxt, 1);
                            stack.push((nxt, 0));
                        }
                        1 => {
                            if let Some(res) = on_back_edge(r, cur, nxt) {
                                return Some(res);
                            }
                        }
                        _ => {
                            if let Some(res) = on_black_revisit(r, cur, nxt) {
                                return Some(res);
                            }
                        }
                    }
                } else {
                    on_finish(cur);
                    state.insert(cur, 2);
                }
            }
        }
        None
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::constraints::Dag;
    use crate::model::Node;

    fn chain() -> Graph<Dag, Node, ()> {
        let mut g: Graph<Dag, Node, ()> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();
        g
    }

    #[test]
    fn reachable_set_excludes_start_and_collects_all_descendants() {
        let g = chain();
        let set = g.bfs_reachable_set(1, Dir::Out);
        assert_eq!(set, HashSet::from([2, 3]));
        let anc = g.bfs_reachable_set(3, Dir::In);
        assert_eq!(anc, HashSet::from([1, 2]));
    }

    #[test]
    fn distances_include_start_at_zero() {
        let g = chain();
        let dist = g.bfs_distances(1, Dir::Out);
        assert_eq!(dist.get(&1), Some(&0));
        assert_eq!(dist.get(&2), Some(&1));
        assert_eq!(dist.get(&3), Some(&2));
        assert_eq!(dist.len(), 3);
    }

    #[test]
    fn indeg_map_counts_parent_backlinks() {
        let g = chain(); // 1 -> 2 -> 3
        let indeg = g.indeg_map();
        assert_eq!(indeg.get(&1), Some(&0));
        assert_eq!(indeg.get(&2), Some(&1));
        assert_eq!(indeg.get(&3), Some(&1));
        assert_eq!(indeg.len(), 3);
    }

    #[test]
    fn kahn_order_matches_topological_order_and_lexicographic() {
        // diamond 1 -> {2,3} -> 4 plus an isolated node 5
        let mut g: Graph<Dag, Node, ()> = Graph::new();
        for id in 1..=5 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        g.link(2, 4).unwrap();
        g.link(3, 4).unwrap();
        assert_eq!(g.kahn_order(|id, _| id), vec![1, 2, 3, 4, 5]);
        assert_eq!(g.kahn_order(|id, _| id), g.topological_order());
        assert_eq!(
            g.kahn_order(|_, n| n.name.clone()),
            g.lexicographical_topological_sort(|n: &Node| n.name.clone())
        );
        // key tie on an antichain: (Reverse<K>, Ix) max-heap pops the LARGEST
        // id first (historical lexicographical tie-break, preserved)
        let mut antichain: Graph<Dag, Node, ()> = Graph::new();
        for id in 1..=3 {
            antichain.add_node(Node::new(id, format!("n{id}")));
        }
        assert_eq!(antichain.kahn_order(|_, _| 0u8), vec![3, 2, 1]);
    }

    #[test]
    fn dfs3_reports_back_edge_black_revisit_and_post_order() {
        // chain 1 -> 2 -> 3: post-order finish hook sees 3, 2, 1; no events
        let g = chain();
        let mut post: Vec<i64> = Vec::new();
        let r: Option<i64> = g.dfs3(
            &[1],
            false,
            |cur| g.get(cur).map(|_| g.children(cur).to_vec()),
            |_| Some(2),
            |_, _, nxt| Some(nxt),
            |_, _, _| None,
            |cur| post.push(cur),
        );
        assert_eq!(r, None);
        assert_eq!(post, vec![3, 2, 1]);

        // 2-cycle 2 <-> 3 plus isolated root 1: back edge witness 2
        // (fixture incohérente via le bypass crate-interne `adj_mut_raw` —
        // chantier A2 : les mutators structurels publics ont disparu)
        let mut g: Graph<Dag, Node, ()> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.adj_mut_raw(2).unwrap().children.push(3);
        g.adj_mut_raw(3).unwrap().parents.push(2);
        g.adj_mut_raw(3).unwrap().children.push(2);
        g.adj_mut_raw(2).unwrap().parents.push(3);
        let r: Option<i64> = g.dfs3(
            &[1, 2, 3],
            false,
            |cur| g.get(cur).map(|_| g.children(cur).to_vec()),
            |_| Some(2),
            |_, _, nxt| Some(nxt),
            |_, _, _| None,
            |_| {},
        );
        assert_eq!(r, Some(2));

        // diamond 1 -> {2,3} -> 4 with a fresh state per root: black revisit
        // of 4 within root 1's DFS -> (1, 4)
        let mut g: Graph<Dag, Node, ()> = Graph::new();
        for id in 1..=4 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        g.link(2, 4).unwrap();
        g.link(3, 4).unwrap();
        let r: Option<(i64, i64)> = g.dfs3(
            &g.root_ids(),
            true,
            |cur| g.get(cur).map(|_| g.children(cur).to_vec()),
            |_| None,
            |_, _, _| None,
            |root, _, nxt| Some((root, nxt)),
            |_| {},
        );
        assert_eq!(r, Some((1, 4)));
    }

    #[test]
    fn depth_map_longest_path_from_any_root() {
        // diamond 1 -> {2,3} -> 4 : depth(4) = 2 via either path.
        // Roots get NO entry (historical contract: callers use
        // unwrap_or(0) / contains_key).
        let mut g: Graph<Dag, Node, ()> = Graph::new();
        for id in 1..=4 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        g.link(2, 4).unwrap();
        g.link(3, 4).unwrap();
        let depth = g.depth_map();
        assert_eq!(depth.get(&1), None); // root: no entry
        assert_eq!(depth.get(&2), Some(&1));
        assert_eq!(depth.get(&3), Some(&1));
        assert_eq!(depth.get(&4), Some(&2));
        assert_eq!(depth.len(), 3);
    }
}
