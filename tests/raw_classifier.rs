//! Integration tests for the public raw-structure classifier.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashSet;

use mirt_core::{ConstraintClass, Dag, Graph, Node, classify_raw_structure};

fn assert_cycle_witness(links: &[(i64, i64)], cycle: &[i64]) {
    assert!(!cycle.is_empty());
    let links: HashSet<(i64, i64)> = links.iter().copied().collect();
    for step in cycle.windows(2) {
        assert!(links.contains(&(step[0], step[1])), "invalid witness step");
    }
    assert!(
        links.contains(&(*cycle.last().unwrap(), cycle[0])),
        "witness must close the cycle"
    );
}

#[test]
fn raw_classifier_handles_empty_and_multitree_inputs() {
    assert_eq!(
        classify_raw_structure::<i64>(&[], &[]),
        ConstraintClass::Multitree
    );
    assert_eq!(
        classify_raw_structure(&[1, 2, 3], &[(1, 2), (2, 3)]),
        ConstraintClass::Multitree
    );
    assert_eq!(
        classify_raw_structure(&[1u32, 2, 3], &[(1, 2), (1, 3)]),
        ConstraintClass::Multitree
    );
}

#[test]
fn raw_classifier_returns_a_diamond_witness() {
    let links = [(1, 2), (1, 3), (2, 4), (3, 4)];
    assert_eq!(
        classify_raw_structure(&[1, 2, 3, 4], &links),
        ConstraintClass::Dag { diamond: (1, 4) }
    );
}

#[test]
fn raw_classifier_returns_a_real_cycle_witness() {
    let links = [(1, 2), (2, 3), (3, 1)];
    match classify_raw_structure(&[1, 2, 3], &links) {
        ConstraintClass::Cyclic { cycle } => {
            assert_eq!(cycle.len(), 3);
            assert_cycle_witness(&links, &cycle);
        }
        other => panic!("expected Cyclic, got {other:?}"),
    }
}

#[test]
fn raw_classifier_reports_a_self_loop_as_a_singleton_cycle() {
    assert_eq!(
        classify_raw_structure(&[7], &[(7, 7)]),
        ConstraintClass::Cyclic { cycle: vec![7] }
    );
}

#[test]
fn raw_classifier_tolerates_undeclared_endpoints_and_duplicates() {
    // The raw classifier describes the supplied structure; GraphBuilder remains
    // the fail-closed construction API and rejects these inputs.
    assert_eq!(
        classify_raw_structure(&[1, 1], &[(1, 2), (1, 2)]),
        ConstraintClass::Multitree
    );
}

#[test]
fn raw_classifier_is_independent_of_input_order() {
    let nodes = [1, 2, 3, 4];
    let links = [(1, 2), (1, 3), (2, 4), (3, 4)];
    let mut reversed_nodes = nodes;
    reversed_nodes.reverse();
    let mut reversed_links = links;
    reversed_links.reverse();

    assert_eq!(
        classify_raw_structure(&nodes, &links),
        classify_raw_structure(&reversed_nodes, &reversed_links)
    );
}

#[test]
fn raw_classifier_matches_the_built_graph_method() {
    let links = [(1, 2), (1, 3), (2, 4), (3, 4)];
    let mut graph: Graph<Dag> = Graph::new();
    for id in 1..=4 {
        graph.add_node(Node::new(id, format!("n{id}")));
    }
    for &(origin, destination) in &links {
        graph.link(origin, destination).unwrap();
    }

    assert_eq!(
        classify_raw_structure(&graph.all_ids(), &links),
        graph.classify_constraints()
    );
}
