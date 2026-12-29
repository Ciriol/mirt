//! Internal breadth-first traversals shared by `model` and `centrality`
//! (MR-6a, backlog note 119 finding G2).
//!
//! Private to the crate — not part of the public API. Only the loops that
//! were byte-for-byte the same pattern are mutualized here:
//!
//! - [`Graph::bfs_reachable_set`] replaces the inline collect loops of
//!   `descendant_ids`, `ancestor_ids` and `try_rebuild_closure`;
//! - [`Graph::bfs_distances`] replaces the inline distance loops of
//!   `centrality`'s `ancestor_distances` and its naive test references.
//!
//! Loops with genuinely different semantics are intentionally NOT
//! mutualized (a comment at each call site says why): `reachable` (early
//! exit on a hot validation path), `lowest_common_ancestor` (early exit at
//! pop time on a target set), `accumulate_from` (Brandes sigma/preds),
//! `compact_ids` (ordered multi-start BFS) and the 3-color DFS family.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::constraints::Constraints;
use crate::index::IndexType;
use crate::model::{Graph, NodeData};

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Set of node ids reachable from `start` by repeatedly following
    /// `neighbors`, **excluding `start` itself**.
    ///
    /// Contract preserved from the historical inline loops: a dangling id
    /// (no node) discovered as a neighbor is included in the result but
    /// never expanded.
    pub(crate) fn bfs_reachable_set(
        &self,
        start: Ix,
        neighbors: impl for<'a> Fn(&'a N) -> &'a [Ix],
    ) -> HashSet<Ix> {
        let mut seen = HashSet::from([start]);
        let mut out = HashSet::new();
        let mut queue = VecDeque::from([start]);
        while let Some(cur) = queue.pop_front() {
            let Some(n) = self.get(cur) else {
                continue;
            };
            for &next in neighbors(n) {
                if seen.insert(next) {
                    out.insert(next);
                    queue.push_back(next);
                }
            }
        }
        out
    }

    /// Distances from `start` following `neighbors`, **including `start`
    /// at distance 0**. Same dangling-id contract as
    /// [`Graph::bfs_reachable_set`].
    pub(crate) fn bfs_distances(
        &self,
        start: Ix,
        neighbors: impl for<'a> Fn(&'a N) -> &'a [Ix],
    ) -> HashMap<Ix, usize> {
        let mut dist: HashMap<Ix, usize> = HashMap::new();
        let mut queue: VecDeque<Ix> = VecDeque::new();
        dist.insert(start, 0);
        queue.push_back(start);
        while let Some(cur) = queue.pop_front() {
            let Some(&dcur) = dist.get(&cur) else {
                continue;
            };
            let Some(n) = self.get(cur) else {
                continue;
            };
            for &next in neighbors(n) {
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
    /// 0 via `get`). MR-6b (note 119 G1): mutualizes the construction
    /// duplicated verbatim in `topological_order`, `depth`,
    /// `topological_generations` and `lexicographical_topological_sort`.
    /// Iteration uses `nodes().keys()` — the exact same order as the
    /// historical inline constructions. `all_topological_sorts` keeps its
    /// own variant (existing parents only) on purpose.
    pub(crate) fn indeg_map(&self) -> HashMap<Ix, usize> {
        let mut indeg: HashMap<Ix, usize> = HashMap::new();
        for &n in self.nodes().keys() {
            indeg.insert(n, self.get(n).map(|x| x.parents().len()).unwrap_or(0));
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
            if let Some(node) = self.get(n) {
                for &c in node.children() {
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
        }
        depth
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
        let set = g.bfs_reachable_set(1, |n: &Node| n.children());
        assert_eq!(set, HashSet::from([2, 3]));
        let anc = g.bfs_reachable_set(3, |n: &Node| n.parents());
        assert_eq!(anc, HashSet::from([1, 2]));
    }

    #[test]
    fn distances_include_start_at_zero() {
        let g = chain();
        let dist = g.bfs_distances(1, |n: &Node| n.children());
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
