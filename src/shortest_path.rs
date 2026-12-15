//! Weighted shortest paths on a constrained multitree/DAG: Dijkstra and A*.
//!
//! Edge costs are supplied by a closure `cost(origin, dest) -> f64`, so the
//! algorithms work for any payload/weight type — e.g. reading stored weights
//! with `|a, b| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY)` on a
//! `Graph<C, N, f64>`, or any domain cost (durations, …). Costs must be
//! **non-negative** (Dijkstra/A* assumption).
//!
//! Refs: Dijkstra 1959; Hart, Nilsson & Raphael 1968 (A*); Cormen et al.,
//! *Introduction to Algorithms*, ch. 24.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use crate::constraints::Constraints;
use crate::model::{Graph, NodeData, NodeId};

/// Result of a shortest-path search: distances from the start and the
/// predecessor map to reconstruct paths.
#[derive(Debug, Clone, PartialEq)]
pub struct ShortestPaths {
    /// `dist[n]` = shortest known cost from the start to `n`.
    pub dist: HashMap<NodeId, f64>,
    /// `pred[n]` = predecessor of `n` on a shortest path from the start.
    pub pred: HashMap<NodeId, NodeId>,
}

impl ShortestPaths {
    /// Reconstruct the path `start -> ... -> target` (both inclusive), or
    /// `None` if `target` is unreachable.
    #[must_use]
    pub fn path_to(&self, start: NodeId, target: NodeId) -> Option<Vec<NodeId>> {
        if target != start && !self.dist.contains_key(&target) {
            return None;
        }
        let mut path = vec![target];
        let mut cur = target;
        while cur != start {
            cur = *self.pred.get(&cur)?;
            path.push(cur);
        }
        path.reverse();
        Some(path)
    }
}

/// f64 wrapper with a total order (non-negative costs) for the binary heap.
fn key(cost: f64) -> Reverse<u64> {
    Reverse(cost.to_bits())
}

impl<C: Constraints, N: NodeData, E> Graph<C, N, E> {
    /// Dijkstra's algorithm from `start`. If `goal` is given, the search stops
    /// as soon as `goal` is settled. `cost(origin, dest)` gives the (non-negative)
    /// cost of each traversed link. O((V + E) log V).
    /// Ref: Dijkstra 1959; Cormen et al., ch. 24.2.
    #[must_use]
    pub fn dijkstra(
        &self,
        start: NodeId,
        goal: Option<NodeId>,
        cost: impl Fn(NodeId, NodeId) -> f64,
    ) -> ShortestPaths {
        let mut dist: HashMap<NodeId, f64> = HashMap::new();
        let mut pred: HashMap<NodeId, NodeId> = HashMap::new();
        if self.get(start).is_none() {
            return ShortestPaths { dist, pred };
        }
        dist.insert(start, 0.0);
        let mut heap: BinaryHeap<(Reverse<u64>, NodeId)> = BinaryHeap::new();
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
            let children: Vec<NodeId> = self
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
    /// `h(n) <=` true remaining cost, `h(goal) = 0`). Falls back to plain
    /// Dijkstra behaviour when the heuristic is zero everywhere.
    /// Ref: Hart, Nilsson & Raphael 1968.
    #[must_use]
    pub fn astar(
        &self,
        start: NodeId,
        goal: NodeId,
        cost: impl Fn(NodeId, NodeId) -> f64,
        h: impl Fn(NodeId) -> f64,
    ) -> Option<ShortestPaths> {
        if self.get(start).is_none() || self.get(goal).is_none() {
            return None;
        }
        let mut dist: HashMap<NodeId, f64> = HashMap::new();
        let mut pred: HashMap<NodeId, NodeId> = HashMap::new();
        dist.insert(start, 0.0);
        let mut heap: BinaryHeap<(Reverse<u64>, NodeId)> = BinaryHeap::new();
        heap.push((key(h(start)), start));
        while let Some((Reverse(_), u)) = heap.pop() {
            if u == goal {
                return Some(ShortestPaths { dist, pred });
            }
            let du = dist[&u];
            let children: Vec<NodeId> = self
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
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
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
        let cost = |a: NodeId, b: NodeId| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY);
        let sp = g.dijkstra(1, Some(4), cost);
        assert_eq!(sp.dist[&4], 2.0); // via 2, not via 3
        assert_eq!(sp.path_to(1, 4), Some(vec![1, 2, 4]));
    }

    #[test]
    fn astar_matches_dijkstra_with_zero_heuristic() {
        let g = weighted_graph();
        let cost = |a: NodeId, b: NodeId| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY);
        let sp = g.astar(1, 4, cost, |_| 0.0).unwrap();
        assert_eq!(sp.dist[&4], 2.0);
        assert_eq!(sp.path_to(1, 4), Some(vec![1, 2, 4]));
    }

    #[test]
    fn astar_unreachable_goal_returns_none() {
        let g = weighted_graph();
        let cost = |a: NodeId, b: NodeId| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY);
        assert!(g.astar(4, 1, cost, |_| 0.0).is_none());
    }
}
