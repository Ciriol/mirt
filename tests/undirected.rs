//! Differential tests for the fail-closed undirected petgraph view.
//!
//! Every case builds the same simple weighted graph twice: as a petgraph
//! `Undirected` reference and as a mirt `Dag` whose edges point from the
//! smaller id to the larger one. The mirt side is then observed only through
//! `Graph::try_undirected()`. Exhaustive four-node graphs and deterministic
//! seeded five/six-node graphs keep the oracle independent from the adapter.

#![cfg(all(feature = "petgraph-compat", not(feature = "unchecked")))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;

use mirt_core::constraints::{Constraints, Dag};
use mirt_core::model::{Graph as MirtGraph, LinkError, Node, NodeData};
use mirt_core::{IndexType, UndirectedError, ValidationError};
use petgraph::Undirected;
use petgraph::algo::articulation_points::articulation_points;
use petgraph::algo::bridges::bridges;
use petgraph::algo::{
    dsatur_coloring, greedy_matching, is_bipartite_undirected, is_cyclic_undirected,
    maximum_matching, min_spanning_tree, min_spanning_tree_prim,
};
use petgraph::data::Element;
use petgraph::graph::NodeIndex;
use petgraph::visit::{
    EdgeRef, IntoEdgeReferences, IntoEdges, IntoNeighbors, IntoNodeReferences, NodeCount,
    NodeIndexable, NodeRef,
};

/// `(u, v, weight)`, always canonicalized with `u < v` in these tests.
type TestEdge = (i64, i64, i64);
type SelectedEdge<E> = ((i64, i64), E);
type CollectedElements<E> = (usize, Vec<SelectedEdge<E>>);
type Mirt = MirtGraph<Dag, Node, i64>;
type Reference = petgraph::Graph<i64, i64, Undirected>;

struct Case {
    mirt: Mirt,
    reference: Reference,
    nodes: Vec<NodeIndex>,
    edges: Vec<TestEdge>,
    n: usize,
}

fn canonical(a: i64, b: i64) -> (i64, i64) {
    if a <= b { (a, b) } else { (b, a) }
}

fn build_case(n: usize, edges: &[TestEdge]) -> Case {
    let mut mirt = Mirt::new();
    let mut reference = Reference::new_undirected();
    let mut nodes = Vec::with_capacity(n);
    for id in 0..n {
        mirt.add_node(Node::new(id as i64, format!("n{id}")));
        nodes.push(reference.add_node(id as i64));
    }

    let mut owned_edges = Vec::with_capacity(edges.len());
    for &(u, v, weight) in edges {
        assert!(
            u >= 0 && u < v && (v as usize) < n,
            "non-canonical edge {u}->{v}"
        );
        mirt.link_weighted(u, v, weight).unwrap();
        reference.add_edge(nodes[u as usize], nodes[v as usize], weight);
        owned_edges.push((u, v, weight));
    }

    Case {
        mirt,
        reference,
        nodes,
        edges: owned_edges,
        n,
    }
}

fn has_edge(case: &Case, a: i64, b: i64) -> bool {
    let pair = canonical(a, b);
    case.edges.iter().any(|&(u, v, _)| canonical(u, v) == pair)
}

fn has_weighted_edge(case: &Case, a: i64, b: i64, weight: i64) -> bool {
    let pair = canonical(a, b);
    case.edges
        .iter()
        .any(|&(u, v, w)| canonical(u, v) == pair && w == weight)
}

struct Dsu {
    parent: Vec<usize>,
}

impl Dsu {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) -> bool {
        let a = self.find(a);
        let b = self.find(b);
        if a == b {
            return false;
        }
        self.parent[b] = a;
        true
    }
}

fn component_count(case: &Case) -> usize {
    let mut dsu = Dsu::new(case.n);
    for &(u, v, _) in &case.edges {
        let _ = dsu.union(u as usize, v as usize);
    }
    let mut count = 0;
    for id in 0..case.n {
        if dsu.find(id) == id {
            count += 1;
        }
    }
    count
}

/// Independent exponential oracle, used only on the tiny differential cases.
fn brute_force_maximum_matching(case: &Case) -> usize {
    fn visit(index: usize, used: u64, chosen: usize, case: &Case, best: &mut usize) {
        if index == case.edges.len() {
            *best = (*best).max(chosen);
            return;
        }
        visit(index + 1, used, chosen, case, best);
        let (u, v, _) = case.edges[index];
        let endpoints = (1_u64 << u) | (1_u64 << v);
        if used & endpoints == 0 {
            visit(index + 1, used | endpoints, chosen + 1, case, best);
        }
    }

    assert!(case.n <= 64);
    let mut best = 0;
    visit(0, 0, 0, case, &mut best);
    best
}

fn collect_elements<N, E>(
    iter: impl Iterator<Item = Element<N, E>>,
    order: &[i64],
) -> CollectedElements<E> {
    let mut node_count = 0;
    let mut edges = Vec::new();
    for element in iter {
        match element {
            Element::Node { .. } => node_count += 1,
            Element::Edge {
                source,
                target,
                weight,
            } => {
                let a = order[source];
                let b = order[target];
                edges.push((canonical(a, b), weight));
            }
        }
    }
    (node_count, edges)
}

fn total_weight(edges: &[SelectedEdge<i64>]) -> i64 {
    edges.iter().map(|(_, weight)| *weight).sum()
}

fn sorted_weighted_edges(mut edges: Vec<SelectedEdge<i64>>) -> Vec<SelectedEdge<i64>> {
    edges.sort_unstable();
    edges
}

fn assert_selected_forest(
    case: &Case,
    selected: &[SelectedEdge<i64>],
    expected_len: Option<usize>,
) {
    if let Some(expected) = expected_len {
        assert_eq!(
            selected.len(),
            expected,
            "wrong forest size in {:?}",
            case.edges
        );
    }
    let mut dsu = Dsu::new(case.n);
    for &((a, b), weight) in selected {
        assert!(a >= 0 && b >= 0 && (a as usize) < case.n && (b as usize) < case.n);
        assert!(has_weighted_edge(case, a, b, weight));
        assert!(
            dsu.union(a as usize, b as usize),
            "selected cycle in {:?}",
            case.edges
        );
    }
}

fn check_case(case: &Case, unique_weights: bool) {
    let view = case.mirt.try_undirected().unwrap();
    let context = || format!("edges={:?}, n={}", case.edges, case.n);

    // View contracts: compact indexing, global edges exactly once, and local
    // edge targets identical to neighbors (including the incoming/outgoing
    // chain order and exact size hints).
    assert_eq!(view.node_bound(), case.n, "{}", context());
    assert_eq!(view.node_count(), case.n, "{}", context());
    for id in 0..case.n {
        let id = id as i64;
        assert_eq!(view.from_index(view.to_index(id)), id);
        assert!(view.to_index(id) < view.node_bound());

        let neighbor_iter = view.neighbors(id);
        let (lower, upper) = neighbor_iter.size_hint();
        let neighbors: Vec<i64> = neighbor_iter.collect();
        assert_eq!(lower, neighbors.len());
        assert_eq!(upper, Some(neighbors.len()));

        let edge_iter = view.edges(id);
        let (lower, upper) = edge_iter.size_hint();
        let incident: Vec<(i64, i64)> = edge_iter
            .map(|edge| {
                assert_eq!(edge.source(), id);
                (edge.target(), *edge.weight())
            })
            .collect();
        assert_eq!(lower, incident.len());
        assert_eq!(upper, Some(incident.len()));
        let targets: Vec<i64> = incident.iter().map(|&(target, _)| target).collect();
        assert_eq!(targets, neighbors, "node {id}: {}", context());
        for &(target, weight) in &incident {
            assert!(has_weighted_edge(case, id, target, weight));
        }
    }

    let node_iter = view.node_references();
    let (lower, upper) = node_iter.size_hint();
    let node_ids: Vec<i64> = node_iter.map(|node| node.id()).collect();
    assert_eq!(lower, node_ids.len());
    assert_eq!(upper, Some(node_ids.len()));
    assert_eq!(node_ids, (0..case.n as i64).collect::<Vec<_>>());
    let view_order = node_ids;

    let edge_iter = view.edge_references();
    let (lower, upper) = edge_iter.size_hint();
    let global_edges: Vec<SelectedEdge<i64>> = edge_iter
        .map(|edge| (canonical(edge.source(), edge.target()), *edge.weight()))
        .collect();
    assert_eq!(lower, global_edges.len());
    assert_eq!(upper, Some(global_edges.len()));
    assert_eq!(global_edges.len(), case.edges.len());
    assert_eq!(
        sorted_weighted_edges(global_edges),
        sorted_weighted_edges(
            case.edges
                .iter()
                .map(|&(u, v, w)| (canonical(u, v), w))
                .collect()
        )
    );

    let reference_order: Vec<i64> = (&case.reference)
        .node_references()
        .map(|node| *node.weight())
        .collect();

    // Cycle and bipartiteness oracles. Bipartiteness is checked from every
    // component because petgraph only explores the start node's component.
    assert_eq!(
        is_cyclic_undirected(view),
        is_cyclic_undirected(&case.reference),
        "{}",
        context()
    );
    for start in 0..case.n {
        assert_eq!(
            is_bipartite_undirected(view, start as i64),
            is_bipartite_undirected(&case.reference, case.nodes[start]),
            "start {start}: {}",
            context()
        );
    }

    // Bridges: exact canonical endpoint sets.
    let actual_bridges: BTreeSet<(i64, i64)> = bridges(view)
        .map(|edge| canonical(edge.source(), edge.target()))
        .collect();
    let expected_bridges: BTreeSet<(i64, i64)> = bridges(&case.reference)
        .map(|edge| canonical(case.reference[edge.source()], case.reference[edge.target()]))
        .collect();
    assert_eq!(actual_bridges, expected_bridges, "{}", context());

    // Maximum matching: petgraph differential plus an independent brute-force
    // cardinality oracle and matching validity/symmetry checks.
    let actual_maximum = maximum_matching(view);
    let expected_maximum = maximum_matching(&case.reference);
    let brute = brute_force_maximum_matching(case);
    assert_eq!(
        actual_maximum.len(),
        expected_maximum.len(),
        "{}",
        context()
    );
    assert_eq!(actual_maximum.len(), brute, "{}", context());
    assert_eq!(expected_maximum.len(), brute, "{}", context());
    let actual_maximum_edges: BTreeSet<(i64, i64)> = actual_maximum
        .edges()
        .map(|(a, b)| canonical(a, b))
        .collect();
    assert_eq!(actual_maximum_edges.len(), actual_maximum.len());
    for id in 0..case.n as i64 {
        if let Some(mate) = actual_maximum.mate(id) {
            assert_eq!(actual_maximum.mate(mate), Some(id));
            assert!(has_edge(case, id, mate));
        }
    }

    // Greedy matching is heuristic: require validity and repeatability, not a
    // prescribed cardinality.
    let greedy_first = greedy_matching(view);
    let greedy_second = greedy_matching(view);
    let first_edges: BTreeSet<(i64, i64)> =
        greedy_first.edges().map(|(a, b)| canonical(a, b)).collect();
    let second_edges: BTreeSet<(i64, i64)> = greedy_second
        .edges()
        .map(|(a, b)| canonical(a, b))
        .collect();
    assert_eq!(first_edges, second_edges, "{}", context());
    assert_eq!(first_edges.len(), greedy_first.len());
    for id in 0..case.n as i64 {
        if let Some(mate) = greedy_first.mate(id) {
            assert_eq!(greedy_first.mate(mate), Some(id));
            assert!(has_edge(case, id, mate));
        }
    }

    // DSATUR is also heuristic: proper coloring and deterministic output,
    // without asserting general minimality.
    let (colors, color_count) = dsatur_coloring(view);
    let (colors_second, color_count_second) = dsatur_coloring(view);
    assert_eq!(color_count, color_count_second, "{}", context());
    assert_eq!(colors.len(), case.n);
    for id in 0..case.n as i64 {
        assert_eq!(colors.get(&id), colors_second.get(&id));
    }
    for &(u, v, _) in &case.edges {
        assert_ne!(colors.get(&u), colors.get(&v), "{}", context());
    }

    // Kruskal: full minimum spanning forest, identical weight and valid forest.
    // With globally unique weights, the exact edge set is also deterministic.
    let (actual_nodes, actual_mst) = collect_elements(min_spanning_tree(view), &view_order);
    let (expected_nodes, expected_mst) =
        collect_elements(min_spanning_tree(&case.reference), &reference_order);
    assert_eq!(actual_nodes, case.n);
    assert_eq!(expected_nodes, case.n);
    assert_eq!(
        total_weight(&actual_mst),
        total_weight(&expected_mst),
        "{}",
        context()
    );
    let components = component_count(case);
    assert_selected_forest(case, &actual_mst, Some(case.n - components));
    assert_selected_forest(case, &expected_mst, Some(case.n - components));
    if unique_weights {
        assert_eq!(
            sorted_weighted_edges(actual_mst.clone()),
            sorted_weighted_edges(expected_mst.clone()),
            "{}",
            context()
        );
    }

    // Prim: consume the complete iterator. On connected graphs, require the
    // same total weight and a spanning tree; disconnected input is explicitly
    // only a one-component algorithm, so just validate the returned forest.
    let (actual_prim_nodes, actual_prim) =
        collect_elements(min_spanning_tree_prim(view), &view_order);
    let (expected_prim_nodes, expected_prim) =
        collect_elements(min_spanning_tree_prim(&case.reference), &reference_order);
    assert_eq!(actual_prim_nodes, case.n);
    assert_eq!(expected_prim_nodes, case.n);
    if case.n > 0 && components == 1 {
        assert_eq!(
            total_weight(&actual_prim),
            total_weight(&expected_prim),
            "{}",
            context()
        );
        assert_selected_forest(case, &actual_prim, Some(case.n - 1));
    } else {
        assert_selected_forest(case, &actual_prim, None);
    }

    // Articulation points: exact id sets after the NodeIndex -> mirt id map.
    let actual_articulation: BTreeSet<i64> = articulation_points(view).into_iter().collect();
    let expected_articulation: BTreeSet<i64> = articulation_points(&case.reference)
        .into_iter()
        .map(|node| case.reference[node])
        .collect();
    assert_eq!(actual_articulation, expected_articulation, "{}", context());
}

#[test]
fn exhaustive_all_64_four_node_simple_graphs() {
    const PAIRS: [(i64, i64); 6] = [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)];
    for mask in 0_usize..64 {
        for equal_weights in [false, true] {
            let edges: Vec<TestEdge> = PAIRS
                .iter()
                .enumerate()
                .filter(|(index, _)| mask & (1_usize << index) != 0)
                .map(|(index, &(u, v))| {
                    let weight = if equal_weights { 7 } else { index as i64 + 1 };
                    (u, v, weight)
                })
                .collect();
            check_case(&build_case(4, &edges), !equal_weights);
        }
    }
}

struct Seed(u64);

impl Seed {
    fn next(&mut self) -> u64 {
        // xorshift64*: local deterministic generator, no new dev-dependency.
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
}

#[test]
fn seeded_five_and_six_node_graphs() {
    let mut seed = Seed(0x4d69_7274_2026_1226);
    for n in [5_usize, 6_usize] {
        for case_index in 0..12 {
            let mut edges = Vec::new();
            for u in 0..n {
                for v in u + 1..n {
                    if seed.next() % 100 < 45 {
                        edges.push((u as i64, v as i64, 0));
                    }
                }
            }
            let unique_weights = case_index % 2 == 0;
            for (index, edge) in edges.iter_mut().enumerate() {
                edge.2 = if unique_weights {
                    index as i64 + 1
                } else {
                    (seed.next() % 3) as i64
                };
            }
            check_case(&build_case(n, &edges), unique_weights);
        }
    }
}

#[test]
fn named_boundary_shapes() {
    let shapes: Vec<(usize, Vec<TestEdge>, bool)> = vec![
        (0, vec![], true),
        (1, vec![], true),
        (4, vec![], true),
        (5, vec![(0, 1, 1), (1, 2, 2), (2, 3, 3), (3, 4, 4)], true),
        (5, vec![(0, 1, 7), (0, 2, 7), (0, 3, 7), (0, 4, 7)], false),
        (3, vec![(0, 1, 1), (0, 2, 2), (1, 2, 3)], true),
        (
            6,
            vec![
                (0, 1, 1),
                (0, 2, 2),
                (1, 2, 3),
                (2, 3, 4),
                (3, 4, 5),
                (3, 5, 6),
                (4, 5, 7),
            ],
            true,
        ),
        (4, vec![(0, 1, 7), (1, 2, 7), (2, 3, 7), (0, 3, 7)], false),
        (6, vec![(0, 1, 1), (1, 2, 2), (3, 4, 3), (4, 5, 4)], true),
        (
            5,
            (0..5)
                .flat_map(|u| (u + 1..5).map(move |v| (u, v)))
                .enumerate()
                .map(|(index, (u, v))| (u, v, index as i64 + 1))
                .collect(),
            true,
        ),
        (
            6,
            (0..3)
                .flat_map(|u| (3..6).map(move |v| (u, v)))
                .enumerate()
                .map(|(index, (u, v))| (u, v, index as i64 + 1))
                .collect(),
            true,
        ),
        (
            5,
            vec![(0, 1, 7), (1, 2, 7), (2, 3, 7), (3, 4, 7), (0, 4, 7)],
            false,
        ),
    ];

    for (n, edges, unique_weights) in shapes {
        check_case(&build_case(n, &edges), unique_weights);
    }
}

fn graph_with_ids(ids: &[i64]) -> Mirt {
    let mut graph = Mirt::new();
    for &id in ids {
        graph.add_node(Node::new(id, format!("n{id}")));
    }
    graph
}

fn weighted_pair() -> Mirt {
    let mut graph = graph_with_ids(&[0, 1]);
    graph.link_weighted(0, 1, 7).unwrap();
    graph
}

fn assert_non_compact(graph: &Mirt, index: usize, expected: i64, actual: i64) {
    match graph.try_undirected() {
        Err(UndirectedError::NonCompactIds {
            index: actual_index,
            expected: actual_expected,
            actual: actual_id,
        }) => {
            assert_eq!(actual_index, index);
            assert_eq!(actual_expected, expected);
            assert_eq!(actual_id, actual);
        }
        other => panic!("expected NonCompactIds, got {other:?}"),
    }
}

#[test]
fn rejects_non_compact_ids_before_node_indexed_allocation() {
    assert_non_compact(&graph_with_ids(&[1]), 0, 0, 1);
    assert_non_compact(&graph_with_ids(&[0, 2]), 1, 1, 2);
    assert_non_compact(&graph_with_ids(&[-1]), 0, 0, -1);
    // This would request an enormous allocation if node_bound() were used
    // before validation; the structured error must return immediately.
    assert_non_compact(&graph_with_ids(&[i64::MAX]), 0, 0, i64::MAX);
}

#[derive(Debug, Clone, Copy)]
struct AllowAny;

impl Constraints for AllowAny {
    fn check_link<G: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
        _graph: &MirtGraph<G, N, E, Ix>,
        _origin: Ix,
        _destination: Ix,
    ) -> Result<(), LinkError<Ix>> {
        Ok(())
    }
}

#[test]
fn rejects_incoherent_and_non_simple_graphs() {
    // Missing weight with otherwise symmetric adjacency.
    let mut missing_weight = graph_with_ids(&[0, 1]);
    missing_weight.get_mut(0).unwrap().add_child(1);
    missing_weight.get_mut(1).unwrap().add_parent(0);
    assert!(matches!(
        missing_weight.try_undirected(),
        Err(UndirectedError::MissingWeight {
            origin: 0,
            destination: 1
        })
    ));

    // Orphan weight after removing both adjacency sides.
    let mut orphan_weight = weighted_pair();
    orphan_weight.get_mut(0).unwrap().remove_child(1);
    orphan_weight.get_mut(1).unwrap().remove_parent(0);
    assert!(matches!(
        orphan_weight.try_undirected(),
        Err(UndirectedError::Validation(ValidationError::OrphanWeight {
            from: 0,
            to: 1
        }))
    ));

    // One-sided adjacency.
    let mut asymmetric = graph_with_ids(&[0, 1]);
    asymmetric.get_mut(0).unwrap().add_child(1);
    assert!(matches!(
        asymmetric.try_undirected(),
        Err(UndirectedError::Validation(
            ValidationError::AsymmetricLink { from: 0, to: 1 }
        ))
    ));

    // Dangling adjacency and payload/storage id mismatch.
    let mut dangling = graph_with_ids(&[0]);
    dangling.get_mut(0).unwrap().add_child(99);
    assert!(matches!(
        dangling.try_undirected(),
        Err(UndirectedError::Validation(ValidationError::DanglingLink {
            from: 0,
            to: 99
        }))
    ));
    let mut mismatched = graph_with_ids(&[0]);
    mismatched.get_mut(0).unwrap().set_id(4);
    assert!(matches!(
        mismatched.try_undirected(),
        Err(UndirectedError::Validation(
            ValidationError::NodeIdMismatch { key: 0, id: 4 }
        ))
    ));

    // Self-loop and duplicate directed adjacency.
    let mut self_loop = graph_with_ids(&[0]);
    self_loop.get_mut(0).unwrap().add_child(0);
    self_loop.get_mut(0).unwrap().add_parent(0);
    assert!(matches!(
        self_loop.try_undirected(),
        Err(UndirectedError::Validation(ValidationError::SelfLoop(0)))
    ));
    let mut duplicate = weighted_pair();
    duplicate.get_mut(0).unwrap().add_child(1);
    assert!(matches!(
        duplicate.try_undirected(),
        Err(UndirectedError::Validation(
            ValidationError::DuplicateLink { from: 0, to: 1 }
        ))
    ));

    // Reciprocal directed edges collapse onto one undirected pair.
    let mut reciprocal: MirtGraph<AllowAny, Node, i64> = MirtGraph::new();
    for id in 0..2 {
        reciprocal.add_node(Node::new(id, format!("n{id}")));
    }
    reciprocal.link_weighted(0, 1, 1).unwrap();
    reciprocal.link_weighted(1, 0, 2).unwrap();
    assert!(matches!(
        reciprocal.try_undirected(),
        Err(UndirectedError::ReciprocalEdges { a: 0, b: 1 })
    ));
}

#[test]
fn directed_cycle_is_accepted_when_undirected_graph_is_simple() {
    let mut graph: MirtGraph<AllowAny, Node, i64> = MirtGraph::new();
    for id in 0..3 {
        graph.add_node(Node::new(id, format!("n{id}")));
    }
    graph.link_weighted(0, 1, 1).unwrap();
    graph.link_weighted(1, 2, 2).unwrap();
    graph.link_weighted(2, 0, 3).unwrap();

    let view = graph.try_undirected().unwrap();
    assert!(is_cyclic_undirected(view));
    assert!(!is_bipartite_undirected(view, 0));
}

#[test]
fn supports_generic_ids_and_non_copy_weights_where_petgraph_does() {
    let mut generic: MirtGraph<Dag, Node<u16>, i64, u16> = MirtGraph::new();
    for id in 0..3_u16 {
        generic.add_node(Node::new(id, format!("n{id}")));
    }
    generic.link_weighted(0, 1, 1).unwrap();
    generic.link_weighted(1, 2, 2).unwrap();
    assert_eq!(maximum_matching(generic.try_undirected().unwrap()).len(), 1);

    // Constructing the view and neighbor-only algorithms do not impose the
    // E: Copy bound required by petgraph's edge-reference algorithms.
    let mut non_copy: MirtGraph<Dag, Node, String> = MirtGraph::new();
    for id in 0..2 {
        non_copy.add_node(Node::new(id, format!("n{id}")));
    }
    non_copy.link_weighted(0, 1, "weight".to_string()).unwrap();
    let view = non_copy.try_undirected().unwrap();
    assert!(is_bipartite_undirected(view, 0));
}

/// Holed-topology fixture shared by the compacted-helper tests: ids 0..6
/// with edges 0→1 (w1), 1→2 (w2), 2→3 (w3), 3→4 (w4), 4→5 (w5), 1→4 (w6),
/// 0→5 (w7), then `remove_node(2)` leaves ids {0, 1, 3, 4, 5} and the
/// undirected edges {0-1, 1-4, 3-4, 4-5, 0-5} with weights {1, 6, 4, 5, 7}.
///
/// Returns the holed mirt graph, the petgraph undirected reference (node
/// weights = original ids, added in `ids` order so `NodeIndex::new(position)`
/// matches `ids[position]`), the sorted remaining original ids and the
/// remaining edges in original ids.
fn holed_case() -> (Mirt, Reference, Vec<i64>, Vec<TestEdge>) {
    let mut mirt = Mirt::new();
    for id in 0..6 {
        mirt.add_node(Node::new(id, format!("n{id}")));
    }
    let initial: [TestEdge; 7] = [
        (0, 1, 1),
        (1, 2, 2),
        (2, 3, 3),
        (3, 4, 4),
        (4, 5, 5),
        (1, 4, 6),
        (0, 5, 7),
    ];
    for (u, v, w) in initial {
        mirt.link_weighted(u, v, w).unwrap();
    }
    mirt.remove_node(2).unwrap(); // hole: ids {0, 1, 3, 4, 5}

    let ids = vec![0, 1, 3, 4, 5];
    let edges: Vec<TestEdge> = vec![(0, 1, 1), (1, 4, 6), (3, 4, 4), (4, 5, 5), (0, 5, 7)];

    let mut reference = Reference::new_undirected();
    for &id in &ids {
        reference.add_node(id);
    }
    for &(u, v, w) in &edges {
        let position = |id: i64| ids.iter().position(|&candidate| candidate == id).unwrap();
        reference.add_edge(NodeIndex::new(position(u)), NodeIndex::new(position(v)), w);
    }
    (mirt, reference, ids, edges)
}

#[test]
fn compacted_helper_accepts_holes_and_maps_results_back() {
    let (mirt, reference, ids, edges) = holed_case();
    let n = ids.len();

    // The plain view still refuses the holed ids…
    assert!(matches!(
        mirt.try_undirected(),
        Err(UndirectedError::NonCompactIds {
            index: 2,
            expected: 2,
            actual: 3
        })
    ));
    // …while the helper compacts a copy and leaves the original unchanged.
    let compacted = mirt.try_undirected_compacted().unwrap();
    assert_eq!(mirt.all_ids(), ids, "original graph must be unchanged");
    assert_eq!(
        compacted.compacted_graph().all_ids(),
        (0..n as i64).collect::<Vec<_>>()
    );

    // Id maps: ascending renumbering, roundtrip both ways, structured None.
    for (position, &original_id) in ids.iter().enumerate() {
        let compact = position as i64;
        assert_eq!(compacted.to_compact(original_id), Some(compact));
        assert_eq!(compacted.to_original(compact), Some(original_id));
        assert_eq!(compacted.id_map().get(&original_id), Some(&compact));
    }
    assert_eq!(compacted.to_original(n as i64), None); // out of range
    assert_eq!(compacted.to_original(-1), None); // negative never panics
    assert_eq!(compacted.to_compact(2), None); // removed node
    assert_eq!(compacted.to_compact(99), None); // unknown id

    let view = compacted.view();
    assert_eq!(view.node_bound(), n);
    assert_eq!(view.node_count(), n);
    assert_eq!(view.edge_references().count(), edges.len());
    for compact in 0..n as i64 {
        assert_eq!(view.from_index(view.to_index(compact)), compact);
    }

    // Differential oracles against the petgraph reference, with mirt results
    // mapped back to the original id space through `to_original`.
    let original = |compact: i64| compacted.to_original(compact).unwrap();

    assert_eq!(is_cyclic_undirected(view), is_cyclic_undirected(&reference));
    assert!(is_cyclic_undirected(view), "fixture contains a 4-cycle");
    for position in 0..n {
        assert_eq!(
            is_bipartite_undirected(view, position as i64),
            is_bipartite_undirected(&reference, NodeIndex::new(position)),
            "start {position}"
        );
    }

    // Bridges: exact canonical endpoint sets in the original id space.
    let actual_bridges: BTreeSet<(i64, i64)> = bridges(view)
        .map(|edge| canonical(original(edge.source()), original(edge.target())))
        .collect();
    let expected_bridges: BTreeSet<(i64, i64)> = bridges(&reference)
        .map(|edge| canonical(reference[edge.source()], reference[edge.target()]))
        .collect();
    assert_eq!(actual_bridges, expected_bridges);
    assert_eq!(actual_bridges, BTreeSet::from([(3, 4)]), "fixture sanity");

    // Articulation points: exact sets in the original id space.
    let actual_articulations: BTreeSet<i64> = articulation_points(view)
        .into_iter()
        .map(original)
        .collect();
    let expected_articulations: BTreeSet<i64> = articulation_points(&reference)
        .into_iter()
        .map(|index| reference[index])
        .collect();
    assert_eq!(actual_articulations, expected_articulations);
    assert_eq!(actual_articulations, BTreeSet::from([4]), "fixture sanity");

    // Maximum matching: identical cardinality plus validity in the original
    // id space (the exact mate set may differ between iterator orders).
    let actual_maximum = maximum_matching(view);
    let expected_maximum = maximum_matching(&reference);
    assert_eq!(actual_maximum.len(), expected_maximum.len());
    assert_eq!(actual_maximum.len(), 2, "fixture sanity");
    let edge_set: BTreeSet<(i64, i64)> = edges.iter().map(|&(u, v, _)| canonical(u, v)).collect();
    for compact in 0..n as i64 {
        if let Some(mate) = actual_maximum.mate(compact) {
            assert_eq!(actual_maximum.mate(mate), Some(compact));
            assert!(
                edge_set.contains(&canonical(original(compact), original(mate))),
                "matched pair must be an edge"
            );
        }
    }

    // Greedy matching is heuristic: validity and repeatability only.
    let greedy_first = greedy_matching(view);
    let greedy_second = greedy_matching(view);
    let first_edges: BTreeSet<(i64, i64)> = greedy_first
        .edges()
        .map(|(a, b)| canonical(original(a), original(b)))
        .collect();
    let second_edges: BTreeSet<(i64, i64)> = greedy_second
        .edges()
        .map(|(a, b)| canonical(original(a), original(b)))
        .collect();
    assert_eq!(first_edges, second_edges);
    assert_eq!(first_edges.len(), greedy_first.len());

    // DSATUR: proper coloring in the original id space, deterministic output.
    let (colors, color_count) = dsatur_coloring(view);
    let (colors_second, color_count_second) = dsatur_coloring(view);
    assert_eq!(color_count, color_count_second);
    assert_eq!(colors.len(), n);
    for compact in 0..n as i64 {
        assert_eq!(colors.get(&compact), colors_second.get(&compact));
    }
    for &(u, v, _) in &edges {
        let (cu, cv) = (
            compacted.to_compact(u).unwrap(),
            compacted.to_compact(v).unwrap(),
        );
        assert_ne!(colors.get(&cu), colors.get(&cv), "edge {u}-{v}");
    }

    // Kruskal: identical total weight against the reference; the fixture is
    // connected, so the forest is a spanning tree of n-1 edges.
    let (actual_nodes, actual_mst) = collect_elements(min_spanning_tree(view), &ids);
    let (expected_nodes, expected_mst) = collect_elements(min_spanning_tree(&reference), &ids);
    assert_eq!(actual_nodes, n);
    assert_eq!(expected_nodes, n);
    assert_eq!(total_weight(&actual_mst), total_weight(&expected_mst));
    assert_eq!(total_weight(&actual_mst), 16, "fixture sanity");
    assert_eq!(actual_mst.len(), n - 1, "fixture sanity");
}

#[test]
fn compacted_helper_refuses_incoherent_and_non_simple_graphs() {
    // Missing weight on a holed graph: the witness stays in the ORIGINAL id
    // space because the structure is validated before any renumbering.
    let mut missing_weight = graph_with_ids(&[1, 3]);
    missing_weight.get_mut(1).unwrap().add_child(3);
    missing_weight.get_mut(3).unwrap().add_parent(1);
    assert!(matches!(
        missing_weight.try_undirected_compacted(),
        Err(UndirectedError::MissingWeight {
            origin: 1,
            destination: 3
        })
    ));

    // Orphan weight: refused, never silently dropped by the compaction.
    let mut orphan_weight = weighted_pair();
    orphan_weight.get_mut(0).unwrap().remove_child(1);
    orphan_weight.get_mut(1).unwrap().remove_parent(0);
    assert!(matches!(
        orphan_weight.try_undirected_compacted(),
        Err(UndirectedError::Validation(ValidationError::OrphanWeight {
            from: 0,
            to: 1
        }))
    ));

    // Dangling adjacency on a holed graph.
    let mut dangling = graph_with_ids(&[1]);
    dangling.get_mut(1).unwrap().add_child(99);
    assert!(matches!(
        dangling.try_undirected_compacted(),
        Err(UndirectedError::Validation(ValidationError::DanglingLink {
            from: 1,
            to: 99
        }))
    ));

    // Reciprocal directed edges on holed ids: witness in original ids.
    let mut reciprocal: MirtGraph<AllowAny, Node, i64> = MirtGraph::new();
    for id in [1, 3] {
        reciprocal.add_node(Node::new(id, format!("n{id}")));
    }
    reciprocal.link_weighted(1, 3, 1).unwrap();
    reciprocal.link_weighted(3, 1, 2).unwrap();
    assert!(matches!(
        reciprocal.try_undirected_compacted(),
        Err(UndirectedError::ReciprocalEdges { a: 1, b: 3 })
    ));
}

#[test]
fn compacted_helper_supports_generic_ids_clone_weights_and_compact_inputs() {
    // Generic Ix with holes.
    let mut generic: MirtGraph<Dag, Node<u16>, i64, u16> = MirtGraph::new();
    for id in [1_u16, 2, 4] {
        generic.add_node(Node::new(id, format!("n{id}")));
    }
    generic.link_weighted(1, 2, 1).unwrap();
    generic.link_weighted(2, 4, 2).unwrap();
    let compacted = generic.try_undirected_compacted().unwrap();
    assert_eq!(compacted.to_original(2), Some(4));
    assert_eq!(compacted.to_compact(4), Some(2));
    assert_eq!(maximum_matching(compacted.view()).len(), 1);

    // E: Clone but not Copy: the copy only needs Clone, and neighbor-only
    // algorithms keep working on the view.
    let mut non_copy: MirtGraph<Dag, Node, String> = MirtGraph::new();
    for id in [1, 3] {
        non_copy.add_node(Node::new(id, format!("n{id}")));
    }
    non_copy.link_weighted(1, 3, "weight".to_string()).unwrap();
    let compacted = non_copy.try_undirected_compacted().unwrap();
    assert!(is_bipartite_undirected(compacted.view(), 0));

    // Already-compact input: identity map.
    let compact_input = weighted_pair();
    let compacted = compact_input.try_undirected_compacted().unwrap();
    assert_eq!(compacted.to_compact(0), Some(0));
    assert_eq!(compacted.to_compact(1), Some(1));
    assert_eq!(compacted.id_map().len(), 2);

    // Empty graph.
    let empty = Mirt::new();
    let compacted = empty.try_undirected_compacted().unwrap();
    assert_eq!(compacted.view().node_count(), 0);
    assert_eq!(compacted.to_original(0), None);
}
