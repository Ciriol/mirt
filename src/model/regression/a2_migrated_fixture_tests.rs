use super::super::*;
use crate::constraints::Dag;

fn node(id: NodeId, name: &str) -> Node {
    Node::new(id, name)
}

fn graph_with(links: &[(NodeId, NodeId)], names: &[(NodeId, &str)]) -> Graph {
    let mut g = Graph::new();
    for (id, name) in names {
        g.add_node(node(*id, name));
    }
    for &(a, b) in links {
        g.link(a, b).unwrap();
    }
    g
}

// Valid multitree: 1->{2,7}, 2->4, 6->3, 3->5, cross link 4->5.
fn p1_graph() -> Graph {
    graph_with(
        &[(1, 2), (1, 7), (2, 4), (6, 3), (3, 5), (4, 5)],
        &[
            (1, "root"),
            (2, "a"),
            (3, "b"),
            (4, "c"),
            (5, "d"),
            (6, "root2"),
            (7, "e"),
        ],
    )
}

fn dag_with(links: &[(NodeId, NodeId)], n: NodeId) -> Graph<Dag> {
    let mut g: Graph<Dag> = Graph::new();
    for id in 1..=n {
        g.add_node(node(id, &format!("n{id}")));
    }
    for &(a, b) in links {
        g.link(a, b).unwrap();
    }
    g
}

#[test]
fn check_invariants_healthy_and_broken() {
    let g = p1_graph();
    assert!(g.check_invariants().is_empty());
    // break it: add a dangling child manually through the raw adjacency
    // bypass (chantier A2: the payload mutators are gone)
    let mut bad = g.clone();
    bad.adj_mut_raw(1).unwrap().children.push(999);
    assert!(bad.check_invariants().iter().any(|p| p.contains("999")));
}

#[test]
fn max_antichain_ignores_dangling_descendants() {
    // Incoherent graph built through the raw adjacency bypass (same way
    // as hand edits / unvalidated imports): node 1 has a dangling child
    // 99. `descendant_ids` includes dangling ids; Dilworth must not panic
    // and must ignore them — same result as the coherent graph 1 -> 2.
    let mut g = dag_with(&[(1, 2)], 2);
    g.adj_mut_raw(1).unwrap().children.push(99);
    let coherent = dag_with(&[(1, 2)], 2);
    assert_eq!(g.max_antichain(), coherent.max_antichain());
    assert_eq!(g.min_chain_cover(), coherent.min_chain_cover());
    assert_eq!(g.max_antichain(), vec![2]);
    assert_eq!(g.min_chain_cover(), vec![vec![1, 2]]);
}

/// Lot 20, constat P3 n°1 — `dilworth_matching` (chemin de `max_antichain`
/// / `min_chain_cover`) ne doit pas paniquer sur un graphe incohérent
/// avec descendant **pendant** : `descendant_ids` s'appuie sur
/// `bfs_reachable_set` dont le contrat inclut les ids dangling dans le
/// résultat, donc `pos[&d]` paniquait (« no entry found for key ») alors
/// que `pos` ne contient que les ids réels du graphe. Post-fix : les ids
/// dangling sont ignorés (`filter_map(pos.get)`), même résultat que le
/// graphe cohérent 1→2 : antichaîne `[2]`, couverture `[[1, 2]]`.
#[test]
fn probe_dilworth_dangling_descendant_never_panics() {
    let mut g: Graph = Graph::new();
    g.add_node(Node::new(1, "a"));
    g.add_node(Node::new(2, "b"));
    g.link(1, 2).unwrap();
    g.adj_mut_raw(1).unwrap().children.push(99); // enfant pendant
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        (g.max_antichain(), g.min_chain_cover())
    }));
    match result {
        Ok((a, cover)) => {
            assert_eq!(
                a,
                vec![2],
                "PROBE lot20: ids pendants ignorés → antichaîne [2], obtenu {a:?}"
            );
            assert_eq!(
                cover,
                vec![vec![1, 2]],
                "PROBE lot20: ids pendants ignorés → couverture [[1, 2]], obtenue {cover:?}"
            );
        }
        Err(_) => panic!(
            "PROBE lot20: max_antichain/min_chain_cover a paniqué (pos[&d] sur id dangling) au lieu d'ignorer l'id"
        ),
    }
}

#[test]
fn classify_forest_as_multitree() {
    // forest: two disjoint chains (1 -> 2, 3 -> 4 -> 5) + one isolated node
    let links = [(1, 2), (3, 4), (4, 5)];
    let g = dag_with(&links, 6);
    assert_eq!(g.classify_constraints(), ConstraintClass::Multitree);
    // same raw node/link lists through the public raw-input classifier
    assert_eq!(
        crate::classify_raw_structure(&[1, 2, 3, 4, 5, 6], &links),
        ConstraintClass::Multitree
    );
    // a forest containing a diamond still classifies as Dag …
    let g = dag_with(&[(1, 2), (1, 3), (2, 4), (3, 4), (5, 6)], 6);
    assert!(matches!(
        g.classify_constraints(),
        ConstraintClass::Dag { .. }
    ));
    // … and a forest containing a cycle classifies as Cyclic (cycle built
    // by raw adjacency injection, the documented use case for
    // classification)
    let mut g = dag_with(&[(1, 2), (3, 4)], 4);
    g.adj_mut_raw(2).unwrap().children.push(1); // 2 -> 1 closes the cycle 1->2->1
    assert!(matches!(
        g.classify_constraints(),
        ConstraintClass::Cyclic { .. }
    ));
}

/// Asserts a cycle witness is real: every consecutive pair (and
/// last->first) must be an actual link of the graph.
fn assert_valid_cycle_witness(g: &Graph<Dag>, cycle: &[NodeId]) {
    assert!(!cycle.is_empty());
    for w in cycle.windows(2) {
        assert!(
            g.has_child(w[0], w[1]),
            "witness step {} -> {} must be a real link",
            w[0],
            w[1]
        );
    }
    assert!(
        g.has_child(*cycle.last().unwrap(), cycle[0]),
        "witness must close the loop"
    );
}

#[test]
fn classify_cycle_with_witness() {
    // Incoherent (cyclic) graph built by raw adjacency injection — the
    // documented use case for classification (unvalidated data).
    let mut g = dag_with(&[(1, 2), (2, 3)], 3);
    g.adj_mut_raw(3).unwrap().children.push(1); // 3 -> 1 closes the cycle 1->2->3->1
    match g.classify_constraints() {
        ConstraintClass::Cyclic { cycle } => {
            assert_valid_cycle_witness(&g, &cycle);
            assert_eq!(cycle.len(), 3);
        }
        other => panic!("expected Cyclic, got {other:?}"),
    }
}

#[test]
fn classify_self_loop() {
    let mut g = dag_with(&[], 1);
    g.adj_mut_raw(1).unwrap().children.push(1); // 1 -> 1
    match g.classify_constraints() {
        ConstraintClass::Cyclic { cycle } => {
            assert_eq!(cycle, vec![1]);
        }
        other => panic!("expected Cyclic, got {other:?}"),
    }
}
