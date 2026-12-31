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
