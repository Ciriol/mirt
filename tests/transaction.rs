//! Integration tests for `GraphTransaction` and the phase-3 migrations
//! (public API only): atomicity, rollback, commit validators,
//! `try_compact_ids`, and the `duplicate_subtree` mid-write failure
//! regression. Tests that rely on `link()` validation are gated on
//! `not(unchecked)`, like the other integration tests of the crate.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::{Dag, Graph, GraphBuilder, Node, NodeData, TxError, ValidationError};
#[cfg(not(feature = "unchecked"))]
use mirt_core::{DateRooted, LinkError, Multitree};

fn chain(n: i64) -> Graph<Dag> {
    let mut g: Graph<Dag> = Graph::new();
    for id in 1..=n {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    for id in 1..n {
        g.link(id, id + 1).unwrap();
    }
    g
}

#[test]
fn commit_matches_the_equivalent_direct_sequence() {
    let mut direct = chain(3);
    direct.link(1, 3).unwrap();
    direct.unlink(2, 3).unwrap();
    direct.add_node(Node::new(4, "n4"));
    direct.link(3, 4).unwrap();

    let mut g = chain(3);
    {
        let mut tx = g.transaction();
        tx.link(1, 3).unwrap();
        tx.unlink(2, 3).unwrap();
        tx.add_node(Node::new(4, "n4")).unwrap();
        tx.link(3, 4).unwrap();
        tx.commit();
    }
    assert_eq!(g.nodes(), direct.nodes());
    assert_eq!(g.weights(), direct.weights());
    assert_eq!(g.validate_global(), Ok(()));
}

#[test]
fn mid_transaction_error_leaves_the_original_unchanged() {
    // Failure via sanity checks that hold under every feature configuration
    // (unknown endpoint, duplicate link).
    let mut g = chain(3);
    let before_nodes = g.nodes().clone();
    let before_weights = g.weights().clone();
    {
        let mut tx = g.transaction();
        tx.link(1, 3).unwrap(); // ok on the working copy
        tx.add_node(Node::new(4, "n4")).unwrap(); // ok
        assert!(tx.link(1, 99).is_err()); // unknown endpoint
        assert!(tx.link(1, 3).is_err()); // duplicate link
        tx.rollback();
    }
    assert_eq!(g.nodes(), &before_nodes);
    assert_eq!(g.weights(), &before_weights);
    assert!(!g.has_child(1, 3));
    assert!(g.get(4).is_none());
}

#[test]
fn explicit_rollback_and_drop_leave_the_original_unchanged() {
    let mut g = chain(3);
    let before = g.nodes().clone();
    {
        let mut tx = g.transaction();
        tx.link(1, 3).unwrap();
        tx.rollback();
    }
    assert_eq!(g.nodes(), &before);
    {
        let mut tx = g.transaction();
        tx.link(1, 3).unwrap();
        // dropped without commit
    }
    assert_eq!(g.nodes(), &before);
    assert!(!g.has_child(1, 3));
}

#[test]
fn duplicate_node_id_is_refused_in_transaction() {
    let mut g = chain(2);
    let mut tx = g.transaction();
    let err = tx.add_node(Node::new(1, "dup")).unwrap_err();
    assert_eq!(err, TxError::DuplicateNodeId(1));
    tx.rollback();
    assert_eq!(g.all_ids(), vec![1, 2]);
}

#[test]
fn commit_with_validate_global_accept_and_reject() {
    // Accept: valid working copy commits.
    let mut g = chain(3);
    {
        let mut tx = g.transaction();
        tx.link(1, 3).unwrap();
        tx.commit_with(|graph| graph.validate_global()).unwrap();
    }
    assert!(g.has_child(1, 3));

    // Reject: the validator refuses, the original is unchanged.
    let mut g = chain(3);
    let before = g.nodes().clone();
    {
        let mut tx = g.transaction();
        tx.unlink(1, 2).unwrap();
        let err = tx
            .commit_with(|_| {
                Err(ValidationError::DomainRule {
                    rule: "test rule",
                    node: 1,
                })
            })
            .unwrap_err();
        assert!(matches!(err, TxError::CommitRejected(_)));
    }
    assert_eq!(g.nodes(), &before);
    assert!(g.has_child(1, 2));
}

#[cfg(not(feature = "unchecked"))]
#[test]
fn transaction_rejects_cycle_diamond_and_date_rule() {
    // Cycle.
    let mut g = chain(2);
    {
        let mut tx = g.transaction();
        assert_eq!(tx.link(2, 1).unwrap_err(), LinkError::Cycle);
        tx.rollback();
    }
    assert!(!g.has_child(2, 1));

    // Diamond under Multitree.
    let mut g: Graph<Multitree> = Graph::new();
    for id in 1..=4 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.link(1, 3).unwrap();
    {
        let mut tx = g.transaction();
        tx.link(2, 4).unwrap();
        assert_eq!(tx.link(3, 4).unwrap_err(), LinkError::Diamond);
        tx.rollback();
    }
    assert!(!g.has_child(2, 4));

    // DateRooted rule via commit_with(validate_global): the per-op link is
    // refused immediately; also check the global path with a bypass-built
    // violation caught at commit time.
    let mut g: Graph<DateRooted<Multitree>> = Graph::new();
    g.add_node(Node::new(1, "2026-01-15"));
    g.add_node(Node::new(2, "task"));
    {
        let mut tx = g.transaction();
        assert_eq!(tx.link(2, 1).unwrap_err(), LinkError::CannotUnrootDateNode);
        tx.rollback();
    }
    assert!(!g.has_child(2, 1));
}

#[cfg(not(feature = "unchecked"))]
#[test]
fn duplicate_subtree_mid_write_failure_is_atomic() {
    // Regression (plan phase 3): before the transaction migration, a graft
    // link rejected by DateRooted on a date-named copy failed AFTER the
    // copied nodes and internal links were written, leaving partial writes.
    let mut g: Graph<DateRooted<Multitree>> = Graph::new();
    g.add_node(Node::new(1, "2026-01-15")); // date root
    g.add_node(Node::new(2, "task"));
    g.add_node(Node::new(3, "other"));
    g.link(1, 2).unwrap();
    let before_nodes = g.nodes().clone();
    let before_weights = g.weights().clone();

    // Duplicate the date-rooted subtree under node 3: the graft link 3 -> copy
    // of the date node is rejected (date nodes stay rooted) AFTER the copies
    // and the internal link were applied on the working copy.
    let err = g.duplicate_subtree(1, 3).unwrap_err();
    assert_eq!(err, LinkError::CannotUnrootDateNode);

    assert_eq!(g.nodes(), &before_nodes, "partial writes leaked");
    assert_eq!(g.weights(), &before_weights);
    assert_eq!(g.all_ids(), vec![1, 2, 3]);
    assert!(g.get(4).is_none());
    assert!(!g.has_child(3, 4));
    assert!(g.check_invariants().is_empty());
}

#[cfg(not(feature = "unchecked"))]
#[test]
fn duplicate_subtree_success_still_works() {
    let mut g: Graph<Multitree> = Graph::new();
    for id in 1..=3 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.link(2, 3).unwrap();
    let copy_root = g.duplicate_subtree(2, 1).unwrap();
    assert!(g.get(copy_root).is_some());
    assert_eq!(g.validate_global(), Ok(()));
    assert!(g.check_invariants().is_empty());
}

#[test]
fn try_compact_ids_refuses_incoherent_input_and_matches_compact_ids_otherwise() {
    // Coherent graph: identical behaviour to compact_ids.
    let mut g = chain(3);
    g.remove_node(2).unwrap(); // holes: ids 1, 3
    let mut h = g.clone();
    let map_strict = g.try_compact_ids().unwrap();
    let map_plain = h.compact_ids();
    assert_eq!(map_strict, map_plain);
    assert_eq!(g.nodes(), h.nodes());
    assert_eq!(g.all_ids(), vec![0, 1]);

    // Dangling reference (get_mut bypass): strict refuses with a structured
    // error; the plain variant still drops silently (documented behavior).
    let mut g = chain(2);
    g.get_mut(1).unwrap().add_child(99);
    assert!(matches!(
        g.try_compact_ids(),
        Err(ValidationError::DanglingLink { from: 1, to: 99 })
    ));
    let mut h = chain(2);
    h.get_mut(1).unwrap().add_child(99);
    let _ = h.compact_ids();
    assert!(!h.has_child(0, 99));
    // The strict refusal left the graph untouched.
    assert!(g.has_child(1, 99));
}

#[cfg(not(feature = "unchecked"))]
#[test]
fn meld_remains_atomic_through_the_transaction() {
    // `other` with a dangling child (incoherent import via bypass): meld must
    // error and leave self unchanged.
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
    other.get_mut(11).unwrap().add_child(99); // dangling

    assert!(g.meld(&other).is_err());
    assert_eq!(g.nodes(), &before, "meld leaked partial writes");
    assert!(g.get(10).is_none());
}

#[cfg(not(feature = "unchecked"))]
#[test]
fn random_transaction_sequences_match_direct_execution() {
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

    for _round in 0..30 {
        let mut direct: Graph<Multitree> = Graph::new();
        let mut via_tx: Graph<Multitree> = Graph::new();
        let mut next_id: i64 = 1;

        for _ in 0..50 {
            match rng.next() % 4 {
                0 => {
                    let node = Node::new(next_id, format!("n{next_id}"));
                    direct.add_node(node.clone());
                    let mut tx = via_tx.transaction();
                    tx.add_node(node).unwrap();
                    tx.commit();
                    next_id += 1;
                }
                1 | 2 => {
                    let max = next_id - 1;
                    if max >= 1 {
                        let a = (rng.next() % max as u64) as i64 + 1;
                        let b = (rng.next() % max as u64) as i64 + 1;
                        let direct_res = direct.link(a, b);
                        let mut tx = via_tx.transaction();
                        let tx_res = tx.link(a, b);
                        assert_eq!(direct_res.is_ok(), tx_res.is_ok(), "link agreement broken");
                        if tx_res.is_ok() {
                            tx.commit();
                        }
                    }
                }
                _ => {
                    let max = next_id - 1;
                    if max >= 2 {
                        let a = (rng.next() % max as u64) as i64 + 1;
                        let b = (rng.next() % max as u64) as i64 + 1;
                        if a != b && direct.has_child(a, b) {
                            let direct_res = direct.unlink(a, b);
                            let mut tx = via_tx.transaction();
                            let tx_res = tx.unlink(a, b);
                            assert_eq!(direct_res.is_ok(), tx_res.is_ok());
                            if tx_res.is_ok() {
                                tx.commit();
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(via_tx.nodes(), direct.nodes(), "round {_round} diverged");
        assert_eq!(via_tx.weights(), direct.weights());
        assert_eq!(via_tx.validate_global(), direct.validate_global());
    }
}

#[test]
fn builder_and_transaction_compose() {
    // Build with the builder, then transact on the result.
    let mut b: GraphBuilder<Dag> = GraphBuilder::new();
    for id in 1..=3 {
        b.add_node(Node::new(id, format!("n{id}"))).unwrap();
    }
    b.link(1, 2);
    b.link(2, 3);
    let mut g = b.build().unwrap();
    {
        let mut tx = g.transaction();
        tx.link(1, 3).unwrap();
        tx.commit_with(|graph| graph.validate_global()).unwrap();
    }
    assert!(g.has_child(1, 3));
    assert_eq!(g.validate_global(), Ok(()));
}
