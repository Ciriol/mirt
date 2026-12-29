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

use std::collections::HashMap;

use crate::constraints::Constraints;
use crate::index::IndexType;
use crate::model::{Graph, NodeData};

impl<C: Constraints, N: NodeData<Ix>, E, Ix: IndexType> Graph<C, N, E, Ix> {
    /// Immediate dominators of every node reachable from `root`.
    /// `idom(root) == root`; unreachable nodes are absent from the map.
    /// Ref: Cooper, Harvey & Kennedy 2001.
    #[must_use]
    pub fn immediate_dominators(&self, root: Ix) -> HashMap<Ix, Ix> {
        // Reachable set + post-order from root. P6 (lot 20, constat 3): the
        // iterative DFS is the shared 3-color core `dfs3`
        // (src/traversal.rs), the same core as `find_cycle`/`find_diamond`;
        // the post-order is recorded through the `on_finish` hook. A
        // dangling id is treated as a leaf (empty adjacency) and recorded in
        // the post-order, exactly as before.
        let starts: &[Ix] = if self.get(root).is_some() {
            std::slice::from_ref(&root)
        } else {
            &[]
        };
        let mut post: Vec<Ix> = Vec::new();
        let _: Option<Ix> = self.dfs3(
            starts,
            false,
            |cur| {
                Some(
                    self.get(cur)
                        .map(|n| n.children().to_vec())
                        .unwrap_or_default(),
                )
            },
            |_| None,
            |_, _, _| None,
            |_, _, _| None,
            |cur| post.push(cur),
        );
        // Reverse post-order and its index (used to walk "up" the dominator tree).
        let rpo: Vec<Ix> = post.iter().rev().copied().collect();
        let rpo_index: HashMap<Ix, usize> = rpo.iter().enumerate().map(|(i, &n)| (n, i)).collect();

        let mut idom: HashMap<Ix, Ix> = HashMap::new();
        if rpo.is_empty() {
            return idom;
        }
        idom.insert(root, root);
        let mut changed = true;
        while changed {
            changed = false;
            for &b in rpo.iter().skip(1) {
                // first processed predecessor
                let preds: Vec<Ix> = self
                    .get(b)
                    .map(|n| n.parents().to_vec())
                    .unwrap_or_default();
                let mut new_idom: Option<Ix> = None;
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
    pub fn dominator_chain(&self, root: Ix, node: Ix) -> Option<Vec<Ix>> {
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
    pub fn dominates(&self, root: Ix, a: Ix, b: Ix) -> bool {
        match self.dominator_chain(root, b) {
            Some(chain) => chain.contains(&a),
            None => false,
        }
    }

    fn intersect_dom(
        &self,
        mut a: Ix,
        mut b: Ix,
        idom: &HashMap<Ix, Ix>,
        rpo_index: &HashMap<Ix, usize>,
    ) -> Ix {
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
#[allow(clippy::unwrap_used, clippy::expect_used)]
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

    /// C4 (lot 2, note 119): root absent from the graph → empty map,
    /// no panic; absent node → `None` chain.
    #[test]
    fn absent_root_yields_empty_map() {
        let mut g: Graph<Dag> = Graph::new();
        g.add_node(Node::new(1, "a"));
        let idom = g.immediate_dominators(99);
        assert!(idom.is_empty());
        assert_eq!(g.dominator_chain(99, 1), None);
        assert!(!g.dominates(99, 1, 1));
        // node absent entirely (early `self.get(node)?` return)
        assert_eq!(g.dominator_chain(1, 99), None);
        assert!(!g.dominates(1, 1, 99));
    }

    /// C4 (lot 2): isolated root (no links at all) maps only itself.
    #[test]
    fn isolated_root_maps_only_itself() {
        let mut g: Graph<Dag> = Graph::new();
        g.add_node(Node::new(1, "a"));
        let idom = g.immediate_dominators(1);
        assert_eq!(idom.len(), 1);
        assert_eq!(idom[&1], 1);
        assert_eq!(g.dominator_chain(1, 1), Some(vec![1]));
        assert!(g.dominates(1, 1, 1));
    }

    /// C4 (lot 2): a whole isolated component (with internal links) is
    /// absent from the result, not just isolated single nodes; each root
    /// sees only its own component.
    #[test]
    fn isolated_component_fully_absent() {
        let mut g: Graph<Dag> = Graph::new();
        for id in 1..=5 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();
        g.link(4, 5).unwrap(); // separate component
        let idom = g.immediate_dominators(1);
        assert_eq!(idom.len(), 3); // 1, 2, 3 only
        assert!(!idom.contains_key(&4));
        assert!(!idom.contains_key(&5));
        assert_eq!(g.dominator_chain(1, 4), None);
        assert_eq!(g.dominator_chain(1, 5), None);
        assert!(!g.dominates(1, 1, 4));
        assert!(!g.dominates(1, 4, 5)); // 4 unreachable from root 1
        // from root 4 the other component is the unreachable one
        let idom4 = g.immediate_dominators(4);
        assert_eq!(idom4.len(), 2);
        assert_eq!(idom4[&4], 4);
        assert_eq!(idom4[&5], 4);
        assert!(!idom4.contains_key(&1));
    }

    /// C4 (lot 2): multiple roots sharing a child — predecessors not
    /// reachable from the chosen root are skipped, and each root gets its
    /// own dominator tree.
    #[test]
    fn multiple_roots_shared_child() {
        // 1 -> 3 <- 2 : two roots, one shared child (no pair has two
        // distinct paths, so no diamond — Dag used to keep the test focused
        // on dominators rather than constraint validation).
        let mut g: Graph<Dag> = Graph::new();
        for id in 1..=3 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 3).unwrap();
        g.link(2, 3).unwrap();
        let idom = g.immediate_dominators(1);
        assert_eq!(idom.len(), 2); // 1 and 3; node 2 unreachable from 1
        assert_eq!(idom[&1], 1);
        assert_eq!(idom[&3], 1); // pred 2 skipped (not reachable from root 1)
        assert!(!idom.contains_key(&2));
        assert_eq!(g.dominator_chain(1, 3), Some(vec![1, 3]));
        assert!(g.dominates(1, 1, 3));
        assert!(!g.dominates(1, 2, 3)); // 2 is on no path from 1
        // symmetric from root 2
        let idom2 = g.immediate_dominators(2);
        assert_eq!(idom2[&3], 2);
        assert!(!idom2.contains_key(&1));
        assert_eq!(g.dominator_chain(2, 3), Some(vec![2, 3]));
    }

    /// C4 (lot 2): deep intersect — a shortcut edge from the root forces
    /// `intersect_dom` to walk up several dominator levels.
    #[test]
    fn deep_intersect_with_root_shortcut() {
        // 1 -> 2 -> 3 -> 4 and 1 -> 4 (a diamond → rejected by Multitree,
        // hence Dag here)
        let mut g: Graph<Dag> = Graph::new();
        for id in 1..=4 {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        g.link(1, 2).unwrap();
        g.link(2, 3).unwrap();
        g.link(3, 4).unwrap();
        g.link(1, 4).unwrap();
        let idom = g.immediate_dominators(1);
        assert_eq!(idom[&1], 1);
        assert_eq!(idom[&2], 1);
        assert_eq!(idom[&3], 2);
        assert_eq!(idom[&4], 1); // direct edge 1->4 avoids 2 and 3
        assert_eq!(g.dominator_chain(1, 4), Some(vec![1, 4]));
        assert_eq!(g.dominator_chain(1, 3), Some(vec![1, 2, 3]));
        assert!(g.dominates(1, 2, 3));
        assert!(!g.dominates(1, 2, 4)); // path 1->4 avoids 2
        assert!(!g.dominates(1, 3, 4));
    }
}
