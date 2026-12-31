use super::super::*;
use crate::constraints::Multitree;

/// Builds a `Multitree` graph with `i32` weights from (id, name) nodes and
/// (origin, dest, weight) links.
fn weighted_graph(nodes: &[(i64, &str)], links: &[(i64, i64, i32)]) -> Graph<Multitree, Node, i32> {
    let mut g: Graph<Multitree, Node, i32> = Graph::new();
    for &(id, name) in nodes {
        g.add_node(Node::new(id, name));
    }
    for &(o, d, w) in links {
        g.link_weighted(o, d, w).expect("valid weighted link");
    }
    g
}

/// Incoherent graph: one symmetric weightless link `1 -> 2` through the
/// raw adjacency bypass (the way incoherent graphs arise in practice:
/// hand edits, unvalidated imports).
fn weightless_link_graph() -> Graph<Multitree, Node, i32> {
    let mut g: Graph<Multitree, Node, i32> = Graph::new();
    g.add_node(Node::new(1, "n1"));
    g.add_node(Node::new(2, "n2"));
    g.adj_mut_raw(1).unwrap().children.push(2);
    g.adj_mut_raw(2).unwrap().parents.push(1);
    g
}

#[test]
fn meld_refuses_a_weightless_link_atomically() {
    // Fail-closed: a weightless link of `other` (incoherent input) is
    // refused with a deterministic witness in `other`'s id space, and the
    // original graph is strictly unchanged.
    let mut a = weighted_graph(&[(1, "root")], &[]);
    let before = a.clone();
    let b = weightless_link_graph();
    let err = a.meld(&b).unwrap_err();
    assert_eq!(
        err,
        LinkError::MissingWeight {
            origin: 1,
            destination: 2,
        }
    );
    assert_eq!(a, before, "meld must be atomic on error");
    // Deterministic witness: same input, same error.
    let mut a2 = weighted_graph(&[(1, "root")], &[]);
    assert_eq!(a2.meld(&b).unwrap_err(), err);
}

#[test]
fn duplicate_subtree_refuses_a_weightless_internal_link_atomically() {
    // Fail-closed: an internal link of the copied subtree without a weight
    // entry is refused; the original graph is strictly unchanged.
    let mut g = weighted_graph(&[(1, "r"), (2, "a"), (3, "b")], &[(1, 2, 10)]);
    // Make the internal link 2 -> 3 weightless through the raw bypass.
    g.add_node(Node::new(3, "b2"));
    g.adj_mut_raw(2).unwrap().children.push(3);
    g.adj_mut_raw(3).unwrap().parents.push(2);
    let before = g.clone();
    let err = g.duplicate_subtree(2, 1).unwrap_err();
    assert_eq!(
        err,
        LinkError::MissingWeight {
            origin: 2,
            destination: 3,
        }
    );
    assert_eq!(g, before, "duplicate_subtree must be atomic on error");
}

#[test]
fn validate_global_rejects_a_link_without_weight() {
    // Defect (note 105): two symmetric payloads carrying 1 -> 2 with no
    // entry in `weights` passed validate_global (only weight -> link was
    // checked, not link -> weight).
    let g = weightless_link_graph();
    assert_eq!(
        g.validate_global(),
        Err(ValidationError::MissingWeight { from: 1, to: 2 })
    );
}

#[test]
fn unlink_on_dangling_adjacency_returns_err_without_panicking() {
    // Defect (note 105): unlink(1, 99) panicked on `.expect("dest in
    // graph")` after a dangling adjacency was created through the bypass.
    let mut g: Graph<Multitree, Node, i32> = Graph::new();
    g.add_node(Node::new(1, "n1"));
    g.adj_mut_raw(1).unwrap().children.push(99);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| g.unlink(1, 99)));
    match result {
        Ok(Err(LinkError::NodeNotFound(99))) => {} // structured error
        Ok(other) => panic!("expected NodeNotFound(99), got {other:?}"),
        Err(_) => panic!("unlink(1, 99) panicked on a dangling adjacency"),
    }
}

// --- Bounded sweep (plan MR 1 §5): neighbouring transformations that
// --- enumerated the weight table now refuse weightless links fail-closed.

#[test]
fn union_refuses_a_weightless_link_of_the_other_graph() {
    // Disjoint id sets (union requires them), weightless link in `other`.
    let a = weighted_graph(&[(10, "a")], &[]);
    let b = weightless_link_graph();
    assert_eq!(
        a.union(&b).unwrap_err(),
        UnionError::InvalidLink(LinkError::MissingWeight {
            origin: 1,
            destination: 2,
        })
    );
}

#[test]
fn intersection_refuses_a_weightless_common_link() {
    let a = weightless_link_graph();
    let b = weightless_link_graph();
    assert_eq!(
        a.intersection(&b).unwrap_err(),
        LinkError::MissingWeight {
            origin: 1,
            destination: 2,
        }
    );
}

#[test]
fn difference_refuses_a_weightless_surviving_link() {
    let a = weightless_link_graph();
    let b: Graph<Multitree, Node, i32> = Graph::new(); // nothing removed
    assert_eq!(
        a.difference(&b).unwrap_err(),
        LinkError::MissingWeight {
            origin: 1,
            destination: 2,
        }
    );
}

#[test]
fn contract_nodes_refuses_a_weightless_incident_link() {
    // keep=1, merge=2; the weightless incident link is 4 -> 2 (a parent
    // of merge different from keep — edges between keep and merge are
    // dropped by semantics and need no weight).
    let mut g = weighted_graph(&[(1, "k"), (2, "m"), (3, "c"), (4, "p")], &[(2, 3, 7)]);
    g.adj_mut_raw(4).unwrap().children.push(2);
    g.adj_mut_raw(2).unwrap().parents.push(4);
    let before = g.clone();
    assert_eq!(
        g.contract_nodes(1, 2).unwrap_err(),
        ContractError::InvalidLink(LinkError::MissingWeight {
            origin: 4,
            destination: 2,
        })
    );
    assert_eq!(g, before, "contract_nodes must be atomic on error");
}

/// Moved from tests/transaction.rs: `other` with a dangling child
/// (incoherent import via the raw bypass): meld must error and leave
/// self unchanged.
#[cfg(not(feature = "unchecked"))]
#[test]
fn meld_remains_atomic_through_the_transaction() {
    let mut g: Graph<Multitree> = Graph::new();
    for id in 1..=3 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    let before = g.nodes().clone();

    let mut other: Graph<Multitree> = Graph::new();
    for id in 10..=11 {
        other.add_node(Node::new(id, format!("n{id}")));
    }
    other.link(10, 11).unwrap();
    other.adj_mut_raw(11).unwrap().children.push(99); // dangling

    assert!(g.meld(&other).is_err());
    assert_eq!(g.nodes(), &before, "meld leaked partial writes");
    assert!(g.get(10).is_none());
}
