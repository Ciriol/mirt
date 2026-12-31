//! Public tests for exact canonical forms of unweighted directed graphs.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, HashMap};

use mirt_core::{
    CanonicalError, CanonicalForm, Constraints, Graph, IndexType, LinkError, Multitree, Node,
    NodeData,
};

#[derive(Debug, Clone, Copy, Default)]
struct AcceptAll;

impl Constraints for AcceptAll {
    fn check_link<G: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
        _graph: &Graph<G, N, E, Ix>,
        _origin: Ix,
        _dest: Ix,
    ) -> Result<(), LinkError<Ix>> {
        Ok(())
    }
}

fn graph_from_edges<C: Constraints>(names: &[&str], edges: &[(i64, i64)]) -> Graph<C> {
    let mut graph = Graph::new();
    for (index, name) in names.iter().enumerate() {
        graph.add_node(Node::new(index as i64 + 1, *name));
    }
    for &(origin, destination) in edges {
        graph.link(origin, destination).unwrap();
    }
    graph
}

fn label_of(node: &Node) -> u64 {
    use std::hash::Hasher;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    node.label_hash(&mut hasher);
    hasher.finish()
}

fn relabeled<C: Constraints>(graph: &Graph<C>, permutation: &[i64]) -> Graph<C> {
    let ids = graph.all_ids();
    assert_eq!(ids.len(), permutation.len());
    let mapping: HashMap<i64, i64> = ids
        .iter()
        .enumerate()
        .map(|(index, &id)| (id, permutation[index]))
        .collect();
    let mut result = Graph::new();
    for &id in ids.iter().rev() {
        let mut node = graph.get(id).unwrap().clone();
        node.set_id(mapping[&id]);
        result.add_node(node);
    }
    let mut edges = Vec::new();
    for &origin in &ids {
        for &destination in graph.children(origin) {
            edges.push((origin, destination));
        }
    }
    edges.reverse();
    for (origin, destination) in edges {
        result
            .link(mapping[&origin], mapping[&destination])
            .unwrap();
    }
    result
}

fn c8() -> Graph<Multitree> {
    graph_from_edges(
        &["x"; 8],
        &[
            (1, 5),
            (2, 5),
            (2, 6),
            (3, 6),
            (3, 7),
            (4, 7),
            (4, 8),
            (1, 8),
        ],
    )
}

fn two_c4() -> Graph<Multitree> {
    graph_from_edges(
        &["x"; 8],
        &[
            (1, 5),
            (2, 5),
            (2, 6),
            (1, 6),
            (3, 7),
            (4, 7),
            (4, 8),
            (3, 8),
        ],
    )
}

#[test]
fn empty_graph_has_an_empty_form_and_honors_the_budget() {
    let graph: Graph<Multitree> = Graph::new();
    let form = graph.canonical_form_with_limit(1).unwrap();
    assert_eq!(form.node_count(), 0);
    assert!(form.labels().is_empty());
    assert!(form.adjacency().is_empty());
    assert!(form.reverse_adjacency().is_empty());
    assert!(matches!(
        graph.canonical_form_with_limit(0),
        Err(CanonicalError::WorkLimitExceeded { .. })
    ));
}

#[test]
fn c8_and_two_c4_are_distinguished_by_form_and_hash() {
    let c8 = c8();
    let two_c4 = two_c4();
    let c8_form = c8.canonical_form().unwrap();
    let two_form = two_c4.canonical_form().unwrap();
    assert_ne!(c8_form, two_form);
    assert_ne!(
        c8.canonical_hash().unwrap(),
        two_c4.canonical_hash().unwrap()
    );

    // The old WL utility remains explicitly WL and retains its known limit.
    assert_eq!(c8.wl_fingerprint(), two_c4.wl_fingerprint());
    assert_eq!(c8.wl_fingerprint_fast(), two_c4.wl_fingerprint_fast());
}

#[test]
fn forms_are_invariant_under_id_renumbering_and_insertion_order() {
    let permutation = [8, 7, 6, 5, 4, 3, 2, 1];
    for graph in [c8(), two_c4()] {
        let expected = graph.canonical_form().unwrap();
        let actual = relabeled(&graph, &permutation).canonical_form().unwrap();
        assert_eq!(actual, expected);
    }
}

#[test]
fn labels_are_part_of_the_colored_form() {
    let first = graph_from_edges::<Multitree>(&["a", "a"], &[(1, 2)]);
    let second = graph_from_edges::<Multitree>(&["a", "b"], &[(1, 2)]);
    assert_ne!(
        first.canonical_form().unwrap(),
        second.canonical_form().unwrap()
    );
}

#[test]
fn work_limit_never_falls_back_to_wl() {
    let graph = graph_from_edges::<Multitree>(&["x", "x", "x"], &[]);
    assert!(matches!(
        graph.canonical_form_with_limit(1),
        Err(CanonicalError::WorkLimitExceeded { .. })
    ));
    assert!(matches!(
        graph.canonical_hash_with_limit(1),
        Err(CanonicalError::WorkLimitExceeded { .. })
    ));
    assert!(graph.canonical_form_with_limit(100).is_ok());
}

/// Independent brute-force representation used only as an isomorphism-class
/// oracle. Its lexicographically smallest encoding need not equal our canonical
/// encoding; the test checks a one-to-one mapping between the two class
/// partitions instead.
fn brute_form(graph: &Graph<AcceptAll>) -> (Vec<u64>, Vec<usize>) {
    const PERMUTATIONS: [[usize; 3]; 6] = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let ids = graph.all_ids();
    assert_eq!(ids.len(), 3);
    let labels: Vec<u64> = ids
        .iter()
        .map(|&id| label_of(graph.get(id).unwrap()))
        .collect();
    let mut adjacency = vec![vec![0usize; 3]; 3];
    for (row, &origin) in ids.iter().enumerate() {
        for &destination in graph.children(origin) {
            let column = ids.iter().position(|&id| id == destination).unwrap();
            adjacency[row][column] += 1;
        }
    }

    let mut best: Option<(Vec<u64>, Vec<usize>)> = None;
    for order in PERMUTATIONS {
        let candidate_labels = order.iter().map(|&index| labels[index]).collect();
        let mut candidate_adjacency = Vec::with_capacity(9);
        for &row in &order {
            for &column in &order {
                candidate_adjacency.push(adjacency[row][column]);
            }
        }
        let candidate = (candidate_labels, candidate_adjacency);
        let replace = match &best {
            Some(current) => candidate < *current,
            None => true,
        };
        if replace {
            best = Some(candidate);
        }
    }
    best.unwrap()
}

#[test]
fn small_directed_graphs_match_brute_force_isomorphism_classes() {
    const PAIRS: [(i64, i64); 6] = [(1, 2), (1, 3), (2, 1), (2, 3), (3, 1), (3, 2)];
    let mut forward: BTreeMap<(Vec<u64>, Vec<usize>), CanonicalForm> = BTreeMap::new();
    let mut reverse: BTreeMap<CanonicalForm, (Vec<u64>, Vec<usize>)> = BTreeMap::new();

    // All directed graphs without self-loops on 3 vertices, with every
    // assignment of two labels. Cycles are allowed by AcceptAll.
    for label_mask in 0..8 {
        let names: Vec<&str> = (0..3)
            .map(|index| {
                if label_mask & (1 << index) == 0 {
                    "a"
                } else {
                    "b"
                }
            })
            .collect();
        for edge_mask in 0..64 {
            let edges: Vec<(i64, i64)> = PAIRS
                .iter()
                .enumerate()
                .filter(|(bit, _)| edge_mask & (1 << bit) != 0)
                .map(|(_, &pair)| pair)
                .collect();
            let graph = graph_from_edges::<AcceptAll>(&names, &edges);
            let form = graph.canonical_form().unwrap();
            let brute = brute_form(&graph);

            if let Some(previous) = forward.get(&brute) {
                assert_eq!(previous, &form, "same brute class, different forms");
            }
            if let Some(previous) = reverse.get(&form) {
                assert_eq!(previous, &brute, "same form, different brute classes");
            }
            forward.insert(brute.clone(), form.clone());
            reverse.insert(form, brute);
        }
    }
}

/// Generate all vertex orders for the independent brute-force oracle. This is
/// intentionally test-only: the production canonicalizer does not enumerate
/// permutations.
fn permutations(nodes: usize) -> Vec<Vec<usize>> {
    fn extend(prefix: &mut Vec<usize>, remaining: &mut Vec<usize>, output: &mut Vec<Vec<usize>>) {
        if remaining.is_empty() {
            output.push(prefix.clone());
            return;
        }
        let mut index = 0;
        while index < remaining.len() {
            let value = remaining.remove(index);
            prefix.push(value);
            extend(prefix, remaining, output);
            prefix.pop();
            remaining.insert(index, value);
            index += 1;
        }
    }

    let mut output = Vec::new();
    extend(&mut Vec::new(), &mut (0..nodes).collect(), &mut output);
    output
}

type BruteForm = (Vec<u64>, Vec<usize>);
type ForwardClasses = BTreeMap<BruteForm, CanonicalForm>;
type ReverseClasses = BTreeMap<CanonicalForm, BruteForm>;

/// Generalized independent oracle for the additional test sizes. As with the
/// original n=3 oracle, only the partition correspondence is checked; the
/// brute-force lexicographic encoding is not expected to equal CanonicalForm.
fn brute_form_with_orders(graph: &Graph<AcceptAll>, orders: &[Vec<usize>]) -> BruteForm {
    let ids = graph.all_ids();
    let nodes = ids.len();
    assert!(orders.iter().all(|order| order.len() == nodes));
    let labels: Vec<u64> = ids
        .iter()
        .map(|&id| label_of(graph.get(id).unwrap()))
        .collect();
    let mut adjacency = vec![vec![0usize; nodes]; nodes];
    for (row, &origin) in ids.iter().enumerate() {
        for &destination in graph.children(origin) {
            let column = ids.iter().position(|&id| id == destination).unwrap();
            adjacency[row][column] += 1;
        }
    }

    let mut best: Option<BruteForm> = None;
    for order in orders {
        let candidate_labels = order.iter().map(|&index| labels[index]).collect();
        let mut candidate_adjacency = Vec::with_capacity(nodes * nodes);
        for &row in order {
            for &column in order {
                candidate_adjacency.push(adjacency[row][column]);
            }
        }
        let candidate = (candidate_labels, candidate_adjacency);
        let replace = match &best {
            Some(current) => candidate < *current,
            None => true,
        };
        if replace {
            best = Some(candidate);
        }
    }
    best.unwrap()
}

fn check_oracle_graph(
    graph: &Graph<AcceptAll>,
    orders: &[Vec<usize>],
    forward: &mut ForwardClasses,
    reverse: &mut ReverseClasses,
) {
    let form = graph.canonical_form().unwrap();
    let brute = brute_form_with_orders(graph, orders);
    if let Some(previous) = forward.get(&brute) {
        assert_eq!(previous, &form, "same brute class, different forms");
    }
    if let Some(previous) = reverse.get(&form) {
        assert_eq!(previous, &brute, "same form, different brute classes");
    }
    forward.insert(brute.clone(), form.clone());
    reverse.insert(form, brute);
}

#[test]
fn four_node_directed_graphs_match_brute_force_isomorphism_classes() {
    const PAIRS: [(i64, i64); 12] = [
        (1, 2),
        (1, 3),
        (1, 4),
        (2, 1),
        (2, 3),
        (2, 4),
        (3, 1),
        (3, 2),
        (3, 4),
        (4, 1),
        (4, 2),
        (4, 3),
    ];
    let orders = permutations(4);
    let mut forward = BTreeMap::new();
    let mut reverse = BTreeMap::new();
    let mut checked = 0usize;

    // All directed graphs without self-loops on 4 vertices, with every
    // assignment of two labels: 16 * 2^12 = 65,536 graphs. This includes
    // cycles, disconnected graphs and every component shape.
    for label_mask in 0..16 {
        let names: Vec<&str> = (0..4)
            .map(|index| {
                if label_mask & (1 << index) == 0 {
                    "a"
                } else {
                    "b"
                }
            })
            .collect();
        for edge_mask in 0..4096 {
            let edges: Vec<(i64, i64)> = PAIRS
                .iter()
                .enumerate()
                .filter(|(bit, _)| edge_mask & (1 << bit) != 0)
                .map(|(_, &pair)| pair)
                .collect();
            let graph = graph_from_edges::<AcceptAll>(&names, &edges);
            check_oracle_graph(&graph, &orders, &mut forward, &mut reverse);
            checked += 1;
        }
    }
    assert_eq!(checked, 65_536, "the n=4 oracle must stay exhaustive");
}

fn random_u64(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    *state
}

fn seeded_graph(nodes: i64, seed: u64, edge_percent: u64, same_label: bool) -> Graph<AcceptAll> {
    let mut state = seed;
    let names: Vec<&str> = (0..nodes)
        .map(|_| {
            if same_label || random_u64(&mut state) & 1 == 0 {
                "a"
            } else {
                "b"
            }
        })
        .collect();
    let mut edges = Vec::new();
    for origin in 1..=nodes {
        for destination in 1..=nodes {
            if origin != destination && random_u64(&mut state) % 100 < edge_percent {
                edges.push((origin, destination));
            }
        }
    }
    graph_from_edges(&names, &edges)
}

/// Six deterministic renumberings: reverse, rotation, component-block swap
/// (or a second rotation for odd sizes), and three seeded Fisher-Yates orders.
fn renumberings(nodes: i64, seed: u64) -> Vec<Vec<i64>> {
    let ids: Vec<i64> = (1..=nodes).collect();
    let mut result = Vec::new();
    result.push(ids.iter().rev().copied().collect());
    result.push(
        ids.iter()
            .map(|&id| if id == nodes { 1 } else { id + 1 })
            .collect(),
    );
    if nodes % 2 == 0 {
        let half = nodes / 2;
        result.push(
            ids.iter()
                .map(|&id| if id <= half { id + half } else { id - half })
                .collect(),
        );
    } else if nodes > 2 {
        result.push(
            ids.iter()
                .map(|&id| {
                    if id + 2 <= nodes {
                        id + 2
                    } else {
                        id + 2 - nodes
                    }
                })
                .collect(),
        );
    } else {
        result.push(ids.clone());
    }

    let mut state = seed;
    for _ in 0..3 {
        let mut permutation = ids.clone();
        let mut index = permutation.len();
        while index > 1 {
            index -= 1;
            let other = (random_u64(&mut state) % (index as u64 + 1)) as usize;
            permutation.swap(index, other);
        }
        result.push(permutation);
    }
    result
}

fn check_renumberings(graph: &Graph<AcceptAll>, nodes: i64, orders: &[Vec<usize>], seed: u64) {
    let expected = graph.canonical_form().unwrap();
    let expected_brute = brute_form_with_orders(graph, orders);
    let renumbered_orders = renumberings(nodes, seed);
    assert_eq!(renumbered_orders.len(), 6);
    for permutation in renumbered_orders {
        let renamed = relabeled(graph, &permutation);
        assert_eq!(
            renamed.canonical_form().unwrap(),
            expected,
            "canonical form changed under renumbering"
        );
        assert_eq!(
            brute_form_with_orders(&renamed, orders),
            expected_brute,
            "brute-force class changed under renumbering"
        );
    }
}

#[test]
fn seeded_five_and_six_node_graphs_match_brute_force_and_renumbering() {
    // 24 seeded graphs (2 sizes × 6 densities × 2 label modes), each checked
    // under six renumberings.
    for nodes in [5, 6] {
        let orders = permutations(nodes as usize);
        let mut forward = BTreeMap::new();
        let mut reverse = BTreeMap::new();
        for (case, edge_percent) in [0, 15, 35, 60, 85, 100].into_iter().enumerate() {
            for same_label in [false, true] {
                let seed = (nodes as u64) * 1_000_003
                    + (case as u64) * 97
                    + if same_label { 1 } else { 0 };
                let graph = seeded_graph(nodes, seed, edge_percent, same_label);
                check_oracle_graph(&graph, &orders, &mut forward, &mut reverse);
                check_renumberings(
                    &graph,
                    nodes,
                    &orders,
                    seed.wrapping_add(0x9E37_79B9_7F4A_7C15),
                );
            }
        }
    }
}

#[test]
fn multicomponent_graphs_match_brute_force_and_component_renumbering() {
    // Four component shapes, each checked under six renumberings.
    let graphs = [
        // 2 + 2 + isolated, with two labels.
        graph_from_edges::<AcceptAll>(&["a", "b", "a", "b", "a"], &[(1, 2), (3, 4)]),
        // Three two-node components, including a directed cycle.
        graph_from_edges::<AcceptAll>(&["a"; 6], &[(1, 2), (2, 1), (3, 4), (5, 6)]),
        // 3 + 2 + isolated, with alternating labels.
        graph_from_edges::<AcceptAll>(&["a", "b", "a", "b", "a", "b"], &[(1, 2), (2, 3), (4, 5)]),
        // 2 + 3 + isolated, with a cycle in the three-node component.
        graph_from_edges::<AcceptAll>(&["a"; 6], &[(1, 2), (3, 4), (4, 5), (5, 3)]),
    ];
    let mut forward = BTreeMap::new();
    let mut reverse = BTreeMap::new();
    for (index, graph) in graphs.iter().enumerate() {
        let nodes = graph.all_ids().len() as i64;
        let orders = permutations(nodes as usize);
        check_oracle_graph(graph, &orders, &mut forward, &mut reverse);
        check_renumberings(graph, nodes, &orders, 0xC0FF_EE00 + index as u64);
    }
}

#[test]
fn brute_force_permutations_are_complete_and_unique() {
    for nodes in 0..=6 {
        let orders = permutations(nodes);
        let expected = (1..=nodes).product::<usize>();
        assert_eq!(orders.len(), expected);
        let unique: std::collections::BTreeSet<_> = orders.iter().collect();
        assert_eq!(unique.len(), expected);
    }
}
