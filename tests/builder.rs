//! Integration tests for `GraphBuilder` (phase 2 of the builder /
//! global-validation plan): public API only. The builder never calls
//! `link()`, so these tests are feature-independent — except the property
//! test that compares against link-by-link construction, gated on
//! `not(unchecked)` like the other integration tests of the crate.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::{
    BuildError, BuildOp, Dag, DateRooted, Graph, GraphBuilder, Multitree, Node, NodeData,
    ValidationError,
};

fn dag_builder(ids: &[i64]) -> GraphBuilder<Dag> {
    let mut b: GraphBuilder<Dag> = GraphBuilder::new();
    for &id in ids {
        b.add_node(Node::new(id, format!("n{id}"))).unwrap();
    }
    b
}

#[test]
fn builder_matches_link_by_link_construction() {
    // Same nodes and edges through both paths: identical graphs.
    // Tree-shaped edge set (single parent per node): valid under Multitree.
    let edges = [(1, 2), (1, 3), (2, 4), (2, 5), (3, 6)];

    let mut direct: Graph<Multitree> = Graph::new();
    for id in 1..=6 {
        direct.add_node(Node::new(id, format!("n{id}")));
    }
    for &(o, d) in &edges {
        direct.link(o, d).unwrap();
    }

    let mut b: GraphBuilder<Multitree> = GraphBuilder::new();
    for id in 1..=6 {
        b.add_node(Node::new(id, format!("n{id}"))).unwrap();
    }
    for &(o, d) in &edges {
        b.link(o, d);
    }
    let built = b.build().unwrap();

    assert_eq!(built.nodes(), direct.nodes());
    assert_eq!(built.weights(), direct.weights());
    assert_eq!(built.validate_global(), Ok(()));
    assert!(built.check_invariants().is_empty());
}

#[test]
fn weighted_builder_matches_link_by_link() {
    let mut direct: Graph<Dag, Node, f64> = Graph::new();
    direct.add_node(Node::new(1, "n1"));
    direct.add_node(Node::new(2, "n2"));
    direct.link_weighted(1, 2, 3.5).unwrap();

    let mut b: GraphBuilder<Dag, Node, f64> = GraphBuilder::new();
    b.add_node(Node::new(1, "n1")).unwrap();
    b.add_node(Node::new(2, "n2")).unwrap();
    b.link_weighted(1, 2, 3.5);
    let built = b.build().unwrap();

    assert_eq!(built.nodes(), direct.nodes());
    assert_eq!(built.weights(), direct.weights());
}

#[test]
fn fail_closed_no_invalid_graph_is_returned() {
    // Cycle.
    let mut b = dag_builder(&[1, 2]);
    b.link(1, 2);
    b.link(2, 1);
    assert!(matches!(
        b.build(),
        Err(BuildError::Validation {
            index: None,
            source: ValidationError::Cycle { .. },
        })
    ));

    // Diamond under Multitree.
    let mut b: GraphBuilder<Multitree> = GraphBuilder::new();
    for id in 1..=4 {
        b.add_node(Node::new(id, format!("n{id}"))).unwrap();
    }
    b.link(1, 2);
    b.link(1, 3);
    b.link(2, 4);
    b.link(3, 4);
    assert!(matches!(
        b.build(),
        Err(BuildError::Validation {
            index: None,
            source: ValidationError::Diamond { .. },
        })
    ));

    // Unknown endpoint, attributed to its operation.
    let mut b = dag_builder(&[1]);
    b.link(1, 99);
    assert!(matches!(
        b.build(),
        Err(BuildError::Validation {
            index: Some(1),
            source: ValidationError::DanglingLink { from: 1, to: 99 },
        })
    ));

    // DateRooted domain rule.
    let mut b: GraphBuilder<DateRooted<Multitree>> = GraphBuilder::new();
    b.add_node(Node::new(1, "2026-01-15")).unwrap();
    b.add_node(Node::new(2, "task")).unwrap();
    b.link(2, 1); // a date node may not receive a parent
    assert!(matches!(
        b.build(),
        Err(BuildError::Validation {
            index: None,
            source: ValidationError::DomainRule { node: 1, .. },
        })
    ));
}

#[test]
fn extend_injects_batch_operations() {
    let mut b: GraphBuilder<Dag> = GraphBuilder::new();
    b.extend([
        BuildOp::Link {
            origin: 1,
            dest: 2,
            weight: (),
        },
        BuildOp::AddNode(Node::new(1, "n1")),
        BuildOp::AddNode(Node::new(2, "n2")),
    ])
    .unwrap();
    let g = b.build().unwrap();
    assert!(g.has_child(1, 2));
    assert_eq!(g.validate_global(), Ok(()));
}

#[test]
fn errors_are_deterministic() {
    fn failing() -> BuildError<i64> {
        let mut b = dag_builder(&[1, 2]);
        b.link(1, 2);
        b.link(2, 1);
        b.build().unwrap_err()
    }
    assert_eq!(failing(), failing());
}

/// Property: for random operation sequences over declared ids, the builder
/// accepts exactly when link-by-link construction accepts every operation
/// (cycle/diamond-freedom is monotone under edge addition, so the final
/// graph is valid iff every prefix is). Gated on `not(unchecked)`:
/// under that feature `link()` accepts everything by design.
#[cfg(not(feature = "unchecked"))]
#[test]
fn builder_agrees_with_link_by_link_on_random_sequences() {
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }
    }
    let mut rng = Rng(0x9E3779B97F4A7C15);

    for _round in 0..40 {
        let mut direct: Graph<Multitree> = Graph::new();
        let mut builder: GraphBuilder<Multitree> = GraphBuilder::new();
        let mut next_id: i64 = 1;
        let mut direct_ok = true;

        for _ in 0..60 {
            match rng.next() % 3 {
                0 => {
                    let node = Node::new(next_id, format!("n{next_id}"));
                    direct.add_node(node.clone());
                    builder.add_node(node).unwrap();
                    next_id += 1;
                }
                _ => {
                    let max = next_id - 1;
                    if max >= 1 {
                        let a = (rng.next() % max as u64) as i64 + 1;
                        let b = (rng.next() % max as u64) as i64 + 1;
                        if direct.link(a, b).is_err() {
                            direct_ok = false;
                        }
                        builder.link(a, b);
                    }
                }
            }
        }

        let built = builder.build();
        assert_eq!(
            built.is_ok(),
            direct_ok,
            "builder and link-by-link disagree (round {_round})"
        );
        if let Ok(g) = built {
            assert_eq!(g.validate_global(), Ok(()));
            assert!(g.check_invariants().is_empty());
        }
    }
}

/// Payload with pre-filled adjacency: only constructible through a custom
/// `NodeData` impl (the adjacency fields of `Node` are private) — exactly
/// what `check_fresh_payload` rejects at declaration time.
#[derive(Clone, Debug, PartialEq)]
struct Smuggled {
    id: i64,
    children: Vec<i64>,
}

impl NodeData<i64> for Smuggled {
    fn id(&self) -> i64 {
        self.id
    }
    fn set_id(&mut self, id: i64) {
        self.id = id;
    }
    fn parents(&self) -> &[i64] {
        &[]
    }
    fn children(&self) -> &[i64] {
        &self.children
    }
    fn add_parent(&mut self, _id: i64) {}
    fn add_child(&mut self, id: i64) {
        self.children.push(id);
    }
    fn remove_parent(&mut self, _id: i64) {}
    fn remove_child(&mut self, id: i64) {
        self.children.retain(|&c| c != id);
    }
    fn clear_links(&mut self) {
        self.children.clear();
    }
}

/// Lot 20, constat P3 n°2 — non-atomicité de `GraphBuilder::add_node` :
/// `seen_ids.insert` avait lieu **avant** `check_fresh_payload` et l'id
/// n'était pas retiré sur le chemin d'erreur, donc après un rejet le
/// builder refusait à tort toute déclaration ultérieure du même id
/// (`DuplicateNodeId` sur un id jamais journalisé). Le rejet doit être
/// atomique : état du builder inchangé, id redevenable.
#[test]
fn add_node_rejected_payload_does_not_consume_the_id() {
    let mut b: GraphBuilder<Dag, Smuggled> = GraphBuilder::new();
    let err = match b.add_node(Smuggled {
        id: 1,
        children: vec![2],
    }) {
        Err(e) => e,
        Ok(_) => panic!("un payload avec adjacency pré-remplie doit être rejeté"),
    };
    assert!(
        matches!(
            err,
            BuildError::Validation {
                source: ValidationError::UnexpectedAdjacency { id: 1 },
                ..
            }
        ),
        "erreur attendue UnexpectedAdjacency{{id:1}}, obtenu {err:?}"
    );
    assert!(b.is_empty(), "aucune opération journalisée après rejet");

    // Comportement fautif avant fix : DuplicateNodeId { index: 0, id: 1 }
    // ici, l'id 1 n'ayant jamais été journalisé.
    {
        let res = b.add_node(Smuggled {
            id: 1,
            children: Vec::new(),
        });
        assert!(
            res.is_ok(),
            "l'id rejeté ne doit pas être consommé : le ré-ajout doit réussir, obtenu {:?}",
            res.err()
        );
    }
    assert_eq!(b.len(), 1, "une seule opération journalisée");

    // Le fail-fast sur doublon reste actif après un ajout accepté.
    let err = match b.add_node(Smuggled {
        id: 1,
        children: Vec::new(),
    }) {
        Err(e) => e,
        Ok(_) => panic!("un doublon d'id doit être refusé"),
    };
    assert!(
        matches!(err, BuildError::DuplicateNodeId { index: 1, id: 1 }),
        "doublon attendu, obtenu {err:?}"
    );

    let g = b.build().unwrap();
    assert_eq!(g.all_ids(), vec![1]);
    assert_eq!(g.validate_global(), Ok(()));
}
