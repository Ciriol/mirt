//! Integration tests for `Graph::validate_global` (phase 1 of the builder /
//! global-validation plan): public API only. Since chantier A2 (note 126) the
//! adjacency lives in `Graph::adj`, so incoherent graphs can no longer be
//! built from `tests/` — those fixtures live in the unit tests of
//! `src/validation.rs` (built through `adj_mut_raw` / `apply_link_raw`, the
//! same way they arise in practice: hand edits, unvalidated imports). Most
//! tests here are feature-independent; only the property test that relies on
//! `link()` rejections is gated on `not(unchecked)`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::{Dag, DateRooted, Graph, Multitree, Node, NodeData};

/// Minimal generic payload: proves `validate_global` is not `Node`-specific.
/// (Chantier A2: the payload carries no adjacency — that lives in the graph.)
#[derive(Clone, Debug, PartialEq)]
struct Payload {
    id: i64,
}

impl Payload {
    fn new(id: i64) -> Self {
        Payload { id }
    }
}

impl NodeData<i64> for Payload {
    fn id(&self) -> i64 {
        self.id
    }
    fn set_id(&mut self, id: i64) {
        self.id = id;
    }
}

fn dag_with(ids: &[i64]) -> Graph<Dag> {
    let mut g: Graph<Dag> = Graph::new();
    for &id in ids {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g
}

#[test]
fn healthy_graphs_pass() {
    // Multitree.
    let mut g: Graph<Multitree> = Graph::new();
    for id in 1..=4 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.link(1, 3).unwrap();
    g.link(2, 4).unwrap();
    assert_eq!(g.validate_global(), Ok(()));

    // Dag with a diamond (allowed under Dag).
    let mut d = dag_with(&[1, 2, 3, 4]);
    d.link(1, 2).unwrap();
    d.link(1, 3).unwrap();
    d.link(2, 4).unwrap();
    d.link(3, 4).unwrap();
    assert_eq!(d.validate_global(), Ok(()));

    // Weighted graph.
    let mut w: Graph<Dag, Node, f64> = Graph::new();
    w.add_node(Node::new(1, "n1"));
    w.add_node(Node::new(2, "n2"));
    w.link_weighted(1, 2, 2.5).unwrap();
    assert_eq!(w.validate_global(), Ok(()));

    // Generic payload.
    let mut p: Graph<Multitree, Payload> = Graph::new();
    p.add_node(Payload::new(1));
    p.add_node(Payload::new(2));
    p.link(1, 2).unwrap();
    assert_eq!(p.validate_global(), Ok(()));

    // Empty graph.
    let e: Graph<Multitree> = Graph::new();
    assert_eq!(e.validate_global(), Ok(()));
}

#[test]
fn diamond_is_allowed_under_dag() {
    // The Multitree rejection (weighted bypass) is covered in-crate in
    // src/validation.rs — the public API cannot build a weighted diamond.
    // The same shape is valid under Dag (built through public link()).
    let mut d = dag_with(&[1, 2, 3, 4]);
    d.link(1, 2).unwrap();
    d.link(1, 3).unwrap();
    d.link(2, 4).unwrap();
    d.link(3, 4).unwrap();
    assert_eq!(d.validate_global(), Ok(()));
}

#[test]
fn date_rooted_domain_rule_accepts_a_rooted_date_node() {
    // Healthy: the date node stays a root (public API only). The bypass
    // violation and the diamond delegation are covered in-crate in
    // src/validation.rs (weighted bypass required).
    let mut g: Graph<DateRooted<Multitree>> = Graph::new();
    g.add_node(Node::new(1, "2026-01-15"));
    g.add_node(Node::new(2, "task"));
    g.link(1, 2).unwrap();
    assert_eq!(g.validate_global(), Ok(()));
}

/// Property: every graph built through validated public ops satisfies
/// `validate_global`, in agreement with `check_invariants`. Gated on
/// `not(unchecked)`: under the `unchecked` feature `link()` accepts
/// everything, so random sequences are not expected to stay valid.
#[cfg(not(feature = "unchecked"))]
#[test]
fn random_valid_constructions_pass_validate_global() {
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
    let mut g: Graph<Multitree> = Graph::new();
    let mut next_id: i64 = 1;
    for _ in 0..300 {
        match rng.next() % 3 {
            0 => {
                g.add_node(Node::new(next_id, format!("n{next_id}")));
                next_id += 1;
            }
            _ => {
                let max = next_id - 1;
                if max >= 1 {
                    let a = (rng.next() % max as u64) as i64 + 1;
                    let b = (rng.next() % max as u64) as i64 + 1;
                    let _ = g.link(a, b); // rejections (cycle/diamond) are fine
                }
            }
        }
        assert!(
            g.validate_global().is_ok(),
            "validated op sequence broke global validation"
        );
        assert_eq!(
            g.validate_global().is_ok(),
            g.check_invariants().is_empty(),
            "validate_global and check_invariants disagree"
        );
    }
}
