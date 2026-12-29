//! Weighted paths on a constrained multitree/DAG: Dijkstra, A* and the
//! DAG longest path.
//!
//! Edge costs are supplied by a closure `cost(origin, dest) -> f64`, so the
//! algorithms work for any payload/weight type — e.g. reading stored weights
//! with `|a, b| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY)` on a
//! `Graph<C, N, f64>`, or any domain cost (durations, …). Dijkstra/A* require
//! **non-negative** costs; `dag_longest_path` is the O(V + E) topological
//! relaxation and tolerates negative costs (a DAG has no cycle to exploit).
//! All three families **skip non-finite link costs** (`!w.is_finite()`, NaN
//! included) — fail-closed: a missing weight rendered `+inf`/`NaN` by the
//! closure is never relaxed and can never win a maximum (review 2026-12-29,
//! constat P2-2).
//!
//! Refs: Dijkstra 1959; Hart, Nilsson & Raphael 1968 (A*); Cormen et al.,
//! *Introduction to Algorithms*, ch. 24 (24.5 for DAG paths); networkx
//! `dag_longest_path`; JGraphT `DAGShortestPath`.

use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, HashMap};

use crate::constraints::Constraints;
use crate::index::IndexType;
use crate::model::{Graph, NodeData};

/// Result of a shortest-path search: distances from the start and the
/// predecessor map to reconstruct paths.
#[derive(Debug, Clone, PartialEq)]
pub struct ShortestPaths<Ix: IndexType = i64> {
    /// `dist[n]` = shortest known cost from the start to `n`.
    pub dist: HashMap<Ix, f64>,
    /// `pred[n]` = predecessor of `n` on a shortest path from the start.
    pub pred: HashMap<Ix, Ix>,
}

impl<Ix: IndexType> ShortestPaths<Ix> {
    /// Reconstruct the path `start -> ... -> target` (both inclusive), or
    /// `None` if `target` is unreachable. Fail-closed (MR-2, backlog note 119
    /// F4): also `None` when the `pred` chain is cyclic or incoherent —
    /// `dist`/`pred` are public fields, so the walk is bounded by
    /// `dist.len()` steps instead of looping forever.
    #[must_use]
    pub fn path_to(&self, start: Ix, target: Ix) -> Option<Vec<Ix>> {
        if target != start && !self.dist.contains_key(&target) {
            return None;
        }
        let mut path = vec![target];
        let mut cur = target;
        // Fail-closed (MR-2, backlog note 119 F4) : `dist`/`pred` sont des
        // champs publics — une map `pred` cyclique est constructible. Borner
        // la marche par le nombre de nœuds atteints (un chemin simple ne peut
        // pas être plus long) et retourner `None` sur cycle détecté, au lieu
        // de boucler indéfiniment.
        let mut steps = 0usize;
        while cur != start {
            steps += 1;
            if steps > self.dist.len() {
                return None;
            }
            cur = *self.pred.get(&cur)?;
            path.push(cur);
        }
        path.reverse();
        Some(path)
    }
}

/// Heap key with a total order over **all** `f64` values for the binary heap.
/// `to_bits()` alone reverses the order on negative values, which made A*
/// suboptimal with an admissible heuristic that is negative away from the
/// goal (review 2026-12-29, constat P2-1). The mapping below mirrors
/// `f64::total_cmp` — flip every bit for negatives, set the sign bit
/// otherwise — so `a < b` implies `key(a) < key(b)` on the whole `f64` range.
fn key(cost: f64) -> Reverse<u64> {
    let bits = cost.to_bits();
    let ordered = if cost.is_sign_negative() {
        !bits
    } else {
        bits ^ (1 << 63)
    };
    Reverse(ordered)
}

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Dijkstra's algorithm from `start`. If `goal` is given, the search stops
    /// as soon as `goal` is settled. `cost(origin, dest)` gives the (non-negative)
    /// cost of each traversed link. O((V + E) log V).
    /// Ref: Dijkstra 1959; Cormen et al., ch. 24.2.
    #[must_use]
    pub fn dijkstra(
        &self,
        start: Ix,
        goal: Option<Ix>,
        cost: impl Fn(Ix, Ix) -> f64,
    ) -> ShortestPaths<Ix> {
        let mut dist: HashMap<Ix, f64> = HashMap::new();
        let mut pred: HashMap<Ix, Ix> = HashMap::new();
        if self.get(start).is_none() {
            return ShortestPaths { dist, pred };
        }
        dist.insert(start, 0.0);
        let mut heap: BinaryHeap<(Reverse<u64>, Ix)> = BinaryHeap::new();
        heap.push((key(0.0), start));
        while let Some((Reverse(_), u)) = heap.pop() {
            if let Some(&d) = dist.get(&u) {
                // stale entry check happens on push side via dist comparison
                let _ = d;
            }
            if goal == Some(u) {
                break;
            }
            let du = dist[&u];
            let children: Vec<Ix> = self
                .get(u)
                .map(|n| n.children().to_vec())
                .unwrap_or_default();
            for v in children {
                let w = cost(u, v);
                if !w.is_finite() || w < 0.0 {
                    continue; // skip unusable / negative-cost links
                }
                let nd = du + w;
                let better = dist.get(&v).map(|&d| nd < d).unwrap_or(true);
                if better {
                    dist.insert(v, nd);
                    pred.insert(v, u);
                    heap.push((key(nd), v));
                }
            }
        }
        ShortestPaths { dist, pred }
    }

    /// A* from `start` to `goal` with heuristic `h(node)` (must be admissible:
    /// `h(n) <=` true remaining cost, `h(goal) = 0`). The heuristic may be
    /// **negative** away from the goal — admissibility only bounds it from
    /// above — and optimality is preserved because the heap key orders all
    /// `f64` monotonically (review 2026-12-29, constat P2-1). Falls back to
    /// plain Dijkstra behaviour when the heuristic is zero everywhere. Link
    /// costs that are non-finite or negative are skipped (fail-safe), as in
    /// [`Graph::dijkstra`].
    /// Ref: Hart, Nilsson & Raphael 1968.
    #[must_use]
    pub fn astar(
        &self,
        start: Ix,
        goal: Ix,
        cost: impl Fn(Ix, Ix) -> f64,
        h: impl Fn(Ix) -> f64,
    ) -> Option<ShortestPaths<Ix>> {
        if self.get(start).is_none() || self.get(goal).is_none() {
            return None;
        }
        let mut dist: HashMap<Ix, f64> = HashMap::new();
        let mut pred: HashMap<Ix, Ix> = HashMap::new();
        dist.insert(start, 0.0);
        let mut heap: BinaryHeap<(Reverse<u64>, Ix)> = BinaryHeap::new();
        heap.push((key(h(start)), start));
        while let Some((Reverse(_), u)) = heap.pop() {
            if u == goal {
                return Some(ShortestPaths { dist, pred });
            }
            let du = dist[&u];
            let children: Vec<Ix> = self
                .get(u)
                .map(|n| n.children().to_vec())
                .unwrap_or_default();
            for v in children {
                let w = cost(u, v);
                if !w.is_finite() || w < 0.0 {
                    continue;
                }
                let nd = du + w;
                let better = dist.get(&v).map(|&d| nd < d).unwrap_or(true);
                if better {
                    dist.insert(v, nd);
                    pred.insert(v, u);
                    heap.push((key(nd + h(v)), v));
                }
            }
        }
        None // goal unreachable
    }

    /// Longest path in the DAG by relaxation in topological order — O(V + E).
    /// Unlike Dijkstra/A*, **negative link costs are allowed** (a DAG has no
    /// cycle to exploit). `cost(origin, dest)` gives the cost of each traversed
    /// link.
    ///
    /// With `start = Some(s)`, returns the longest path starting at `s` (the
    /// trivial path `[s]` of cost 0 if `s` has no outgoing link); with
    /// `start = None`, the longest path anywhere in the graph (networkx
    /// `dag_longest_path` semantics). Returns `(path, total_cost)`, both
    /// endpoints inclusive, or `None` if the graph is empty or `s` is unknown.
    /// **Non-finite link costs are skipped** (fail-closed, like
    /// [`Graph::dijkstra`]): a missing weight rendered `+inf` or `NaN` by the
    /// `cost` closure is never relaxed and can never win the maximum
    /// (review 2026-12-29, constat P2-2). On a tie for the maximum cost, the
    /// **smallest node id** wins, so the returned witness is deterministic
    /// across processes (D1, MR-5); the maximum is computed with `total_cmp`
    /// (total order).
    /// Ref: Cormen et al., ch. 24.5; networkx `dag_longest_path`; JGraphT
    /// `DAGShortestPath`.
    #[must_use]
    pub fn dag_longest_path(
        &self,
        start: Option<Ix>,
        cost: impl Fn(Ix, Ix) -> f64,
    ) -> Option<(Vec<Ix>, f64)> {
        let order = self.topological_order();
        if order.is_empty() {
            return None;
        }
        let mut dist: HashMap<Ix, f64> = HashMap::new();
        let mut pred: HashMap<Ix, Ix> = HashMap::new();
        match start {
            Some(s) => {
                self.get(s)?; // unknown start -> None
                dist.insert(s, 0.0);
            }
            None => {
                // every node may start the longest path
                for &v in &order {
                    dist.insert(v, 0.0);
                }
            }
        }
        for &u in &order {
            let Some(&du) = dist.get(&u) else {
                continue; // unreachable from `start`
            };
            if let Some(n) = self.get(u) {
                for &v in n.children() {
                    // No per-edge dangling guard here: on an incoherent graph
                    // a dangling child id may enter `dist`/`pred`, but (a) the
                    // end selection below filters to real nodes, and (b)
                    // predecessor values are always origins taken from
                    // `order` (real nodes), so the reconstructed chain from a
                    // real end only contains real nodes. Note: the `cost`
                    // closure may then be called with an unknown id —
                    // incoherent graphs already yield meaningless results.
                    let w = cost(u, v);
                    if !w.is_finite() {
                        // Non-finite cost (e.g. a missing weight rendered
                        // +inf/NaN by the closure): skipped, fail-closed,
                        // exactly like dijkstra/astar (review 2026-12-29,
                        // constat P2-2).
                        continue;
                    }
                    let nd = du + w;
                    let better = dist.get(&v).map(|&d| nd > d).unwrap_or(true);
                    if better {
                        dist.insert(v, nd);
                        pred.insert(v, u);
                    }
                }
            }
        }
        // End selection restricted to real nodes: on an incoherent graph a
        // dangling child id may have received a dist entry above, but it must
        // not become the path endpoint (O(V) filter instead of an O(E)
        // per-edge guard).
        // End selection restricted to real nodes, iterated in **ascending id
        // order** (`all_ids` is sorted): on a cost tie the **smallest id**
        // wins, so the witness is deterministic across processes (D1, MR-5 —
        // previously `dist.iter().max_by(...)` let the randomized HashMap
        // iteration order pick the tied endpoint). `total_cmp` keeps NaN costs
        // deterministic (total order). Dangling `dist` entries are skipped by
        // construction: `all_ids` lists real nodes only, and `dist.get` skips
        // nodes without an entry.
        let mut best: Option<(Ix, f64)> = None;
        for &id in self.all_ids().iter() {
            let Some(&d) = dist.get(&id) else {
                continue;
            };
            if best.is_none_or(|(_, b)| d.total_cmp(&b) == Ordering::Greater) {
                best = Some((id, d));
            }
        }
        let (end, total) = best?;
        let mut path = vec![end];
        let mut cur = end;
        // Bounded reconstruction: a simple path cannot visit more nodes than
        // the graph contains, so capping the walk at `order.len()` steps
        // guarantees termination even if the predecessor map contains a cycle
        // (incoherent graph) — no visited-set allocation needed.
        for _ in 0..order.len() {
            let Some(&p) = pred.get(&cur) else {
                break;
            };
            path.push(p);
            cur = p;
        }
        path.reverse();
        Some((path, total))
    }

    /// Total cost of the longest path (see [`Graph::dag_longest_path`]) without
    /// reconstructing the path — standalone relaxation, no predecessor map.
    /// `None` under the same conditions. Non-finite link costs are skipped
    /// (fail-closed, same contract as [`Graph::dag_longest_path`], review
    /// 2026-12-29 constat P2-2); the maximum over the remaining distances is
    /// computed with `total_cmp` (total order), so the result cannot depend on
    /// the hash-map iteration order (D1, MR-5).
    #[must_use]
    pub fn dag_longest_path_length(
        &self,
        start: Option<Ix>,
        cost: impl Fn(Ix, Ix) -> f64,
    ) -> Option<f64> {
        let order = self.topological_order();
        if order.is_empty() {
            return None;
        }
        let mut dist: HashMap<Ix, f64> = HashMap::new();
        match start {
            Some(s) => {
                self.get(s)?;
                dist.insert(s, 0.0);
            }
            None => {
                for &v in &order {
                    dist.insert(v, 0.0);
                }
            }
        }
        for &u in &order {
            let Some(&du) = dist.get(&u) else {
                continue;
            };
            if let Some(n) = self.get(u) {
                for &v in n.children() {
                    // No per-edge dangling guard (see `dag_longest_path`):
                    // phantom dist entries are filtered out at the max below.
                    let w = cost(u, v);
                    if !w.is_finite() {
                        // Non-finite cost: skipped, fail-closed, exactly
                        // like `dag_longest_path` / dijkstra / astar
                        // (review 2026-12-29, constat P2-2).
                        continue;
                    }
                    let nd = du + w;
                    let better = dist.get(&v).map(|&d| nd > d).unwrap_or(true);
                    if better {
                        dist.insert(v, nd);
                    }
                }
            }
        }
        // Max restricted to real nodes: a dangling child id may have received
        // a dist entry above but must not win the maximum (O(V) filter
        // instead of an O(E) per-edge guard).
        dist.iter()
            .filter(|(id, _)| self.nodes().contains_key(id))
            .map(|(_, &d)| d)
            .fold(None, |best, d| {
                Some(match best {
                    // `total_cmp` (total order, NaN included): the max no
                    // longer depends on the iteration order, even with NaN
                    // costs (D1, MR-5) — `b >= d` was false on both sides
                    // with NaN. Identical to `b >= d` for non-NaN values.
                    Some(b) if b.total_cmp(&d) != Ordering::Less => b,
                    _ => d,
                })
            })
    }

    /// Longest path reading the **stored edge weights** directly (`E: Into<f64>`),
    /// without a cost closure: the relaxation walks the real links in
    /// topological order with one weight lookup per link. Same semantics as
    /// [`Graph::dag_longest_path`] with `cost = |a, b| edge_weight(a, b)`.
    /// Returns `(path, total_cost)` or `None` under the same conditions.
    ///
    /// Only weights backing a real link (the origin lists the destination as
    /// child) are considered: on an incoherent graph (e.g. deserialized
    /// without validation) the weights map may hold orphan entries, which
    /// are ignored **by construction** — the walk iterates real links only,
    /// so no phantom edge can ever be relaxed. Dangling child ids are
    /// skipped as in [`Graph::dag_longest_path`], and stored **non-finite**
    /// weights (`+inf`/`NaN`) are skipped too (fail-closed, same contract as
    /// the closure variants, review 2026-12-29 constat P2-2). On a tie for
    /// the maximum cost, the **smallest node id** wins (deterministic
    /// witness, D1/MR-5).
    #[must_use]
    pub fn dag_longest_path_weighted(&self, start: Option<Ix>) -> Option<(Vec<Ix>, f64)>
    where
        E: Copy + Into<f64>,
    {
        let order = self.topological_order();
        if order.is_empty() {
            return None;
        }
        let mut dist: HashMap<Ix, f64> = HashMap::new();
        let mut pred: HashMap<Ix, Ix> = HashMap::new();
        match start {
            Some(s) => {
                self.get(s)?;
                dist.insert(s, 0.0);
            }
            None => {
                for &v in &order {
                    dist.insert(v, 0.0);
                }
            }
        }
        for &u in &order {
            let Some(&du) = dist.get(&u) else {
                continue;
            };
            let Some(n) = self.get(u) else {
                continue;
            };
            for &v in n.children() {
                if self.get(v).is_none() {
                    continue; // dangling child id: ignore, never panic
                }
                // one weight lookup per real link; orphan weight entries
                // (no such link) are never visited — ignored by construction
                let Some(w) = self.weights().get(&(u, v)) else {
                    continue; // real link without stored weight: not relaxed
                };
                let w: f64 = (*w).into();
                if !w.is_finite() {
                    continue; // stored non-finite weight: not relaxed (P2-2)
                }
                let nd = du + w;
                let better = dist.get(&v).map(|&d| nd > d).unwrap_or(true);
                if better {
                    dist.insert(v, nd);
                    pred.insert(v, u);
                }
            }
        }
        // Same deterministic end selection as `dag_longest_path` (D1, MR-5):
        // ascending id order, smallest id wins a cost tie, `total_cmp` keeps
        // NaN deterministic. Dangling children were already skipped in the
        // relaxation loop above, so every `dist` key is a real node.
        let mut best: Option<(Ix, f64)> = None;
        for &id in self.all_ids().iter() {
            let Some(&d) = dist.get(&id) else {
                continue;
            };
            if best.is_none_or(|(_, b)| d.total_cmp(&b) == Ordering::Greater) {
                best = Some((id, d));
            }
        }
        let (end, total) = best?;
        let mut path = vec![end];
        let mut cur = end;
        // Bounded reconstruction: a simple path cannot visit more nodes than
        // the graph contains, so capping the walk at `order.len()` steps
        // guarantees termination even if the predecessor map contains a cycle
        // (incoherent graph) — no visited-set allocation needed.
        for _ in 0..order.len() {
            let Some(&p) = pred.get(&cur) else {
                break;
            };
            path.push(p);
            cur = p;
        }
        path.reverse();
        Some((path, total))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::model::Node;

    fn weighted_graph() -> Graph<crate::Dag, Node, f64> {
        // 1 -> 2 (1.0), 1 -> 3 (4.0), 2 -> 4 (1.0), 3 -> 4 (1.0)
        let mut g: Graph<crate::Dag, Node, f64> = Graph::new();
        for id in 1..=4 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link_weighted(1, 2, 1.0).unwrap();
        g.link_weighted(1, 3, 4.0).unwrap();
        g.link_weighted(2, 4, 1.0).unwrap();
        g.link_weighted(3, 4, 1.0).unwrap();
        g
    }

    #[test]
    fn dijkstra_finds_shortest_cost_and_path() {
        let g = weighted_graph();
        let cost = |a: i64, b: i64| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY);
        let sp = g.dijkstra(1, Some(4), cost);
        assert_eq!(sp.dist[&4], 2.0); // via 2, not via 3
        assert_eq!(sp.path_to(1, 4), Some(vec![1, 2, 4]));
    }

    #[test]
    fn astar_matches_dijkstra_with_zero_heuristic() {
        let g = weighted_graph();
        let cost = |a: i64, b: i64| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY);
        let sp = g.astar(1, 4, cost, |_| 0.0).unwrap();
        assert_eq!(sp.dist[&4], 2.0);
        assert_eq!(sp.path_to(1, 4), Some(vec![1, 2, 4]));
    }

    #[test]
    fn astar_unreachable_goal_returns_none() {
        let g = weighted_graph();
        let cost = |a: i64, b: i64| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY);
        assert!(g.astar(4, 1, cost, |_| 0.0).is_none());
    }

    /// P2-1 (review 2026-12-29): the heap key must order the **whole** `f64`
    /// range monotonically — plain `to_bits()` reverses negatives, which made
    /// A* suboptimal with an admissible negative heuristic.
    #[test]
    fn key_orders_all_f64_monotonically() {
        let vals = [
            f64::NEG_INFINITY,
            -5.0,
            -1.0,
            -0.0,
            0.0,
            1.0,
            5.0,
            f64::INFINITY,
        ];
        for pair in vals.windows(2) {
            assert!(
                key(pair[0]).0 < key(pair[1]).0,
                "key({}) = {:#x} must be < key({}) = {:#x}",
                pair[0],
                key(pair[0]).0,
                pair[1],
                key(pair[1]).0
            );
        }
    }

    /// P2-1: A* stays optimal with an admissible heuristic that is negative
    /// away from the goal (integration-level pin in `tests/shortest_path.rs`).
    #[test]
    fn astar_admissible_negative_heuristic_is_optimal() {
        // 1 -> 2 (10), 1 -> 3 (1), 3 -> 2 (1); h(2) = 0, h(_) = -5 otherwise.
        let mut g: Graph<crate::Dag, Node, f64> = Graph::new();
        for id in [1, 2, 3] {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link_weighted(1, 2, 10.0).unwrap();
        g.link_weighted(1, 3, 1.0).unwrap();
        g.link_weighted(3, 2, 1.0).unwrap();
        let cost = |a: i64, b: i64| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY);
        let h = |n: i64| if n == 2 { 0.0 } else { -5.0 };
        let sp = g.astar(1, 2, cost, h).unwrap();
        assert_eq!(sp.dist[&2], 2.0);
        assert_eq!(sp.path_to(1, 2), Some(vec![1, 3, 2]));
    }

    /// P2-2 (review 2026-12-29): non-finite costs are skipped fail-closed in
    /// the whole `dag_longest_path*` family (integration-level pins in
    /// `tests/shortest_path.rs`).
    #[test]
    fn dag_longest_path_skips_non_finite_costs() {
        let mut g: Graph<crate::Dag, Node, f64> = Graph::new();
        for id in [1, 2, 3] {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link_weighted(1, 2, 5.0).unwrap();
        g.link_weighted(1, 3, 1.0).unwrap();
        let cost = |a: i64, b: i64| {
            if (a, b) == (1, 3) {
                f64::INFINITY // missing weight rendered +inf by the closure
            } else {
                g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY)
            }
        };
        let (path, total) = g.dag_longest_path(Some(1), cost).unwrap();
        assert_eq!(path, vec![1, 2]);
        assert_eq!(total, 5.0);
        assert_eq!(g.dag_longest_path_length(Some(1), cost), Some(5.0));
    }

    /// Diamond DAG with a negative link: 1->2 (2), 1->3 (5), 2->4 (-10),
    /// 3->4 (1), 4->5 (3), plus an isolated node 6.
    fn dag_graph() -> Graph<crate::Dag, Node, f64> {
        let mut g: Graph<crate::Dag, Node, f64> = Graph::new();
        for id in 1..=6 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link_weighted(1, 2, 2.0).unwrap();
        g.link_weighted(1, 3, 5.0).unwrap();
        g.link_weighted(2, 4, -10.0).unwrap(); // negative cost allowed in a DAG
        g.link_weighted(3, 4, 1.0).unwrap();
        g.link_weighted(4, 5, 3.0).unwrap();
        g
    }

    #[test]
    fn dag_longest_path_from_start_picks_max_and_allows_negative() {
        let g = dag_graph();
        let cost = |a: i64, b: i64| g.edge_weight(a, b).copied().unwrap_or(f64::NEG_INFINITY);
        // via 3 then 5: 5 + 1 + 3 = 9 beats via 2: 2 - 10 + 3 = -5
        let (path, total) = g.dag_longest_path(Some(1), cost).unwrap();
        assert_eq!(path, vec![1, 3, 4, 5]);
        assert_eq!(total, 9.0);
        assert_eq!(g.dag_longest_path_length(Some(1), cost), Some(9.0));
    }

    #[test]
    fn dag_longest_path_global_ignores_isolated_zero() {
        let g = dag_graph();
        let cost = |a: i64, b: i64| g.edge_weight(a, b).copied().unwrap_or(f64::NEG_INFINITY);
        let (path, total) = g.dag_longest_path(None, cost).unwrap();
        assert_eq!(path, vec![1, 3, 4, 5]);
        assert_eq!(total, 9.0); // isolated node 6 only reaches 0.0
    }

    #[test]
    fn dag_longest_path_edge_cases() {
        let cost = |_a: i64, _b: i64| 1.0;
        // empty graph -> None
        let empty: Graph<crate::Dag, Node, f64> = Graph::new();
        assert_eq!(empty.dag_longest_path(None, cost), None);
        assert_eq!(empty.dag_longest_path(Some(1), cost), None);
        // unknown start -> None
        let g = dag_graph();
        assert_eq!(g.dag_longest_path(Some(99), cost), None);
        // start without outgoing link -> trivial path of cost 0
        let (path, total) = g.dag_longest_path(Some(5), cost).unwrap();
        assert_eq!(path, vec![5]);
        assert_eq!(total, 0.0);
        // isolated node as start -> trivial path
        let (path, total) = g.dag_longest_path(Some(6), cost).unwrap();
        assert_eq!(path, vec![6]);
        assert_eq!(total, 0.0);
    }

    #[test]
    fn dag_longest_path_weighted_matches_closure_version() {
        let g = dag_graph();
        // same answers as the closure-based version (weights stored as f64)
        let (path, total) = g.dag_longest_path_weighted(Some(1)).unwrap();
        assert_eq!(path, vec![1, 3, 4, 5]);
        assert_eq!(total, 9.0);
        let (path, total) = g.dag_longest_path_weighted(None).unwrap();
        assert_eq!(path, vec![1, 3, 4, 5]);
        assert_eq!(total, 9.0);
        // edge cases mirror the closure version
        let empty: Graph<crate::Dag, Node, f64> = Graph::new();
        assert_eq!(empty.dag_longest_path_weighted(None), None);
        assert_eq!(g.dag_longest_path_weighted(Some(99)), None);
        let (path, total) = g.dag_longest_path_weighted(Some(5)).unwrap();
        assert_eq!(path, vec![5]);
        assert_eq!(total, 0.0);
    }

    #[test]
    fn dag_longest_path_on_multitree_matches_deepest_chain() {
        // multitree (unique paths): 1->2, 2->3, 1->4 ; longest from 1 is 1->2->3
        let mut g: Graph<crate::Multitree, Node, f64> = Graph::new();
        for id in 1..=4 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link_weighted(1, 2, 1.5).unwrap();
        g.link_weighted(2, 3, 2.5).unwrap();
        g.link_weighted(1, 4, 1.0).unwrap();
        let cost = |a: i64, b: i64| g.edge_weight(a, b).copied().unwrap_or(f64::NEG_INFINITY);
        let (path, total) = g.dag_longest_path(Some(1), cost).unwrap();
        assert_eq!(path, vec![1, 2, 3]);
        assert_eq!(total, 4.0);
        assert!(g.check_invariants().is_empty());
    }
}
