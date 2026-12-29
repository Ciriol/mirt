//! C5 anti-drift probes: self-loop guard in `Constraints::check_link`
//! (defense-in-depth, maintainer arbitration 2026-12-29 — the API guards in
//! `Graph::validate_new_link` / `Graph::link_weighted` already reject
//! `origin == dest`; the trait itself now rejects it too, aligning direct
//! trait calls with the documented "no self-loops" contract).
//!
//! Public API only. Removing the O(1) guard from the trait impls must make
//! tests 1-3 fail (a self-loop would fall through to `reaches(a, a) == false`
//! and return `Ok(())`).

use mirt_core::constraints::{Constraints, Dag, DateRooted, Multitree};
use mirt_core::model::{Graph, LinkError, Node};

/// Pins: a direct `<Multitree as Constraints>::check_link(&g, 7, 7)` call is
/// rejected with `LinkError::SelfLoop` — both on an empty graph (the id is
/// absent: the guard is a pure id comparison and performs no lookup) and once
/// node 7 exists. Anti-drift: without the guard this returns `Ok(())`.
#[test]
fn multitree_check_link_rejects_self_loop() {
    let mut g: Graph<Multitree, Node, ()> = Graph::new();
    assert!(matches!(
        <Multitree as Constraints>::check_link(&g, 7, 7),
        Err(LinkError::SelfLoop)
    ));
    g.add_node(Node::new(7, "n7"));
    assert!(matches!(
        <Multitree as Constraints>::check_link(&g, 7, 7),
        Err(LinkError::SelfLoop)
    ));
}

/// Pins: same contract for the relaxed `Dag` set — a direct trait call on a
/// self-loop is `Err(LinkError::SelfLoop)`, not `Ok(())`.
#[test]
fn dag_check_link_rejects_self_loop() {
    let mut g: Graph<Dag, Node, ()> = Graph::new();
    assert!(matches!(
        <Dag as Constraints>::check_link(&g, 7, 7),
        Err(LinkError::SelfLoop)
    ));
    g.add_node(Node::new(7, "n7"));
    assert!(matches!(
        <Dag as Constraints>::check_link(&g, 7, 7),
        Err(LinkError::SelfLoop)
    ));
}

/// Pins the check ORDER in `DateRooted<C>::check_link`: the date rule runs
/// before the delegation, so `CannotUnrootDateNode` wins on a self-loop whose
/// destination is a date node, while a self-loop on a non-date node hits the
/// guard inherited from the wrapped set (`SelfLoop`).
#[test]
fn date_rooted_self_loop_order() {
    let mut g: Graph<DateRooted<Multitree>, Node, ()> = Graph::new();
    let d = 1i64;
    let x = 2i64;
    // Strict YYYY-MM-DD name on a root node => `is_date_node()` is true.
    g.add_node(Node::new(d, "2026-12-29"));
    g.add_node(Node::new(x, "task"));
    assert!(matches!(
        <DateRooted<Multitree> as Constraints>::check_link(&g, d, d),
        Err(LinkError::CannotUnrootDateNode)
    ));
    assert!(matches!(
        <DateRooted<Multitree> as Constraints>::check_link(&g, x, x),
        Err(LinkError::SelfLoop)
    ));
}

/// Pins that the pre-existing `check_link` behavior on non-self-loop inputs is
/// unchanged by the new guard: valid links still return `Ok(())` (including
/// when no diamond would be created) and a real cycle is still reported as
/// `Err(LinkError::Cycle)`.
///
/// Note: with only the link 1→2 present, `check_link(&g, 3, 1)` is `Ok(())`
/// (there is no path 1⇝3, so 3→1 creates no cycle); the actual cycle case on
/// this graph is `check_link(&g, 2, 1)`, since 1⇝2 already exists.
#[test]
fn check_link_valid_and_cycle_paths_unchanged() {
    let mut g: Graph<Multitree, Node, ()> = Graph::new();
    g.add_node(Node::new(1, "n1"));
    g.add_node(Node::new(2, "n2"));
    g.add_node(Node::new(3, "n3"));
    assert!(matches!(g.link(1, 2), Ok(())));
    assert!(<Multitree as Constraints>::check_link(&g, 2, 3).is_ok());
    // No diamond: no pre-existing path 1⇝3 closes a second path via 1→3.
    assert!(<Multitree as Constraints>::check_link(&g, 1, 3).is_ok());
    // Cycle: 1⇝2 exists, so 2→1 would close a cycle.
    assert!(matches!(
        <Multitree as Constraints>::check_link(&g, 2, 1),
        Err(LinkError::Cycle)
    ));
}

/// Pins that the public API behavior is unchanged: the API-level self-loop
/// guards still fire before `check_link` is ever called (node existence is
/// checked first, so node 7 must exist for `SelfLoop` rather than
/// `NodeNotFound`).
#[test]
fn api_self_loop_guard_unchanged() {
    let mut g: Graph<Multitree, Node, ()> = Graph::new();
    g.add_node(Node::new(7, "n7"));
    assert!(matches!(
        g.validate_new_link(7, 7),
        Err(LinkError::SelfLoop)
    ));
    assert!(matches!(g.clone().link(7, 7), Err(LinkError::SelfLoop)));
}
