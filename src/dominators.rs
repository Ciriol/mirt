//! Dominators of a DAG rooted at a given node: a node `d` **dominates** `n`
//! if every directed path from the root to `n` passes through `d`. The
//! **immediate dominator** `idom(n)` is the unique dominator of `n` closest
//! to `n` (all other dominators of `n` also dominate `idom(n)`).
//!
//! Computed with the iterative data-flow algorithm of Cooper, Harvey &
//! Kennedy, "A Simple, Fast Dominance Algorithm" (2001), over a reverse
//! post-order of the nodes reachable from `root` — O(V · E) worst case,
//! near-linear in practice. Pertinent for any constrained DAG: a dominator is
//! a "mandatory passage" node (e.g. a blocking task in a multitree).
//!
//! Only nodes reachable from `root` appear in the result; `idom(root)` is
//! `root` itself by convention.

use std::collections::{HashMap, HashSet};

use crate::constraints::Constraints;
use crate::model::{Graph, NodeData, NodeId};

impl<C: Constraints, N: NodeData, E> Graph<C, N, E> {
    /// Immediate dominators of every node reachable from `root`.
    /// `idom(root) == root`; unreachable nodes are absent from the map.
    /// Ref: Cooper, Harvey & Kennedy 2001.
    #[must_use]
    pub fn immediate_dominators(&self, root: NodeId) -> HashMap<NodeId, NodeId> {
        // Reachable set + post-order from root.
        let mut post: Vec<NodeId> = Vec::new();
        let mut visited: HashSet<NodeId> = HashSet::new();
        if self.get(root).is_some() {
            // iterative DFS recording post-order
            let mut stack: Vec<(NodeId, usize)> = vec![(root, 0)];
            visited.insert(root);
            while let Some((cur, idx)) = stack.pop() {
                let children: Vec<NodeId> = self
                    .get(cur)
                    .map(|n| n.children().to_vec())
                    .unwrap_or_default();
                if idx < children.len() {
                    stack.push((cur, idx + 1));
                    let nxt = children[idx];
                    if visited.insert(nxt) {
                        stack.push((nxt, 0));
                    }
                } else {
                    post.push(cur);
                }
            }
        }
        // Reverse post-order and its index (used to walk "up" the dominator tree).
        let rpo: Vec<NodeId> = post.iter().rev().copied().collect();
        let rpo_index: HashMap<NodeId, usize> = rpo
            .iter()
            .enumerate()
            .map(|(i, &n)| (n, i))
            .collect();

        let mut idom: HashMap<NodeId, NodeId> = HashMap::new();
        if rpo.is_empty() {
            return idom;
        }
        idom.insert(root, root);
        let mut changed = true;
        while changed {
            changed = false;
            for &b in rpo.iter().skip(1) {
                // first processed predecessor
                let preds: Vec<NodeId> = self
                    .get(b)
                    .map(|n| n.parents().to_vec())
                    .unwrap_or_default();
                let mut new_idom: Option<NodeId> = None;
                for &p in &preds {
                    if !rpo_index.contains_key(&p) {
                        continue; // unreachable from root
                    }
                    if p == root || idom.contains_key(&p) {
                        new_idom = Some(match new_idom {
                            None => p,
                            Some(cur) => self.intersect_dom(cur, p, &idom, &rpo_index),
                        });
                    }
                }
                if let Some(ni) = new_idom
                    && idom.get(&b) != Some(&ni)
                {
                    idom.insert(b, ni);
                    changed = true;
                }
            }
        }
        idom
    }

    /// All dominators of `node` (from `root` down to `node`), or `None` if
    /// `node` is unreachable from `root`.
    #[must_use]
    pub fn dominator_chain(&self, root: NodeId, node: NodeId) -> Option<Vec<NodeId>> {
        self.get(node)?;
        let idom = self.immediate_dominators(root);
        if !idom.contains_key(&node) {
            return None;
        }
        let mut chain = vec![node];
        let mut cur = node;
        while cur != root {
            cur = *idom.get(&cur)?;
            chain.push(cur);
        }
        chain.reverse();
        Some(chain)
    }

    /// Whether `a` dominates `b` (every path `root -> b` passes through `a`).
    #[must_use]
    pub fn dominates(&self, root: NodeId, a: NodeId, b: NodeId) -> bool {
        match self.dominator_chain(root, b) {
            Some(chain) => chain.contains(&a),
            None => false,
        }
    }

    fn intersect_dom(
        &self,
        mut a: NodeId,
        mut b: NodeId,
        idom: &HashMap<NodeId, NodeId>,
        rpo_index: &HashMap<NodeId, usize>,
    ) -> NodeId {
        while a != b {
            while rpo_index[&a] > rpo_index[&b] {
                a = idom[&a];
            }
            while rpo_index[&b] > rpo_index[&a] {
                b = idom[&b];
            }
        }
        a
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::constraints::Dag;
    use crate::model::Node;

    // diamond DAG: 1 -> 2, 1 -> 3, 2 -> 4, 3 -> 4  (allowed under Dag)
    fn diamond() -> Graph<Dag, Node, ()> {
        let mut g: Graph<Dag> = Graph::new();
        for id in 1..=4 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(1, 3).unwrap();
        g.link(2, 4).unwrap();
        g.link(3, 4).unwrap();
        g
    }

    #[test]
    fn diamond_only_root_dominates_bottom() {
        let g = diamond();
        let idom = g.immediate_dominators(1);
        assert_eq!(idom[&1], 1);
        assert_eq!(idom[&2], 1);
        assert_eq!(idom[&3], 1);
        assert_eq!(idom[&4], 1); // both paths go through 1 only
        assert!(g.dominates(1, 1, 4));
        assert!(!g.dominates(1, 2, 4)); // 1->3->4 avoids 2
        assert_eq!(g.dominator_chain(1, 4), Some(vec![1, 4]));
    }

    #[test]
    fn chain_has_full_dominance() {
        let mut g: Graph = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();
        assert!(g.dominates(1, 2, 3));
        assert_eq!(g.dominator_chain(1, 3), Some(vec![1, 2, 3]));
    }

    #[test]
    fn unreachable_node_absent() {
        let mut g: Graph = Graph::new();
        g.add_node(Node::new(1, "a"));
        g.add_node(Node::new(2, "b")); // isolated
        let idom = g.immediate_dominators(1);
        assert!(!idom.contains_key(&2));
        assert_eq!(g.dominator_chain(1, 2), None);
    }
}
