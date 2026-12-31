//! Regression tests for code-scanning audit lot B (alerts #2, #1/#14, #9,
//! #7, #10, #11, #12): incoherent graphs (hand-crafted or deserialized
//! without validation) must never cause an infinite loop, an OOM, a stack
//! overflow or a panic. All graphs are built by struct literal so the
//! tests are independent of the `unchecked` feature.
use super::super::*;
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

/// Alert #7: hash functions indexed child labels by id — panic on a
/// dangling child. WL fingerprints and canonical forms must be panic-free.
#[test]
fn wl_fingerprints_no_panic_on_dangling_child() {
    let mut nodes = HashMap::new();
    nodes.insert(1, node(1, vec![], vec![2, 99])); // 99 dangling
    nodes.insert(2, node(2, vec![1], vec![]));
    let g = graph(nodes);
    let _ = g.wl_fingerprint();
    let _ = g.wl_fingerprint_fast();
    let _ = g.dfs_sequence_hash();
    assert!(g.canonical_form().is_ok());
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
