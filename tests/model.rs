//! Integration tests for the public API of `mirt_core::model` (moved out of
//! `src/model.rs` — see the wiki Roadmap).
//!
//! These tests assume constraint validation is active (default). They are
//! skipped when the `unchecked` feature is enabled, since `unchecked` allows
//! invalid graphs (cycles, diamonds) by design.

#![cfg(not(feature = "unchecked"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;

use mirt_core::constraints::{Dag, DateRooted, Multitree};

#[cfg(feature = "dates")]
use mirt_core::date::{self, parse_date};
#[cfg(feature = "dates")]
use mirt_core::model::DAY_START_OFFSET_HOURS;
use mirt_core::model::{
    Graph, LinkError, Node, NodeData, NodeId, Status, is_date_name, validate_node_name,
};

fn node(id: NodeId, name: &str) -> Node {
    Node::new(id, name)
}

fn graph_with(links: &[(NodeId, NodeId)], names: &[(NodeId, &str)]) -> Graph {
    let mut g = Graph::new();
    for (id, name) in names {
        g.add_node(node(*id, name));
    }
    for &(o, d) in links {
        g.link(o, d).unwrap();
    }
    g
}

#[test]
fn date_names() {
    assert!(is_date_name("2020-11-10"));
    assert!(!is_date_name("2020-13-10"));
    assert!(!is_date_name("2020-11-31"));
    assert!(!is_date_name("2020-1-1"));
    assert!(!is_date_name("hello"));
    assert!(!is_date_name(""));
    assert_eq!(
        validate_node_name("2020-11-10"),
        Err("name reserved (date format)".to_string())
    );
    assert!(validate_node_name("ok").is_ok());
    assert!(validate_node_name("").is_err());
    assert!(validate_node_name(&"x".repeat(101)).is_err());
    assert!(validate_node_name(&"x".repeat(100)).is_ok());

    // Multi-scale date names (D1, semantic zoom): bare year, ISO week,
    // instant, deep time.
    assert!(is_date_name("2026"));
    assert!(is_date_name("2026-W03"));
    assert!(is_date_name("2026-w03")); // lowercase separator
    assert!(!is_date_name("2019-W53")); // 2019 has 52 ISO weeks
    assert!(!is_date_name("2026-W54"));
    assert!(is_date_name("2026-01-15T14:30"));
    assert!(is_date_name("2026-01-15T14:30:45.123"));
    assert!(is_date_name("2026-01-15t14:30")); // lowercase separator
    assert!(!is_date_name("2026-01-15T24:00"));
    assert!(!is_date_name("2026-01-15T14:60"));
    assert!(is_date_name("65 Ma"));
    assert!(is_date_name("12000 BP"));
    assert!(is_date_name("12ka"));
    assert!(!is_date_name("-65 Ma"));
    assert!(!is_date_name("ABT 1900")); // GEDCOM modifiers: not a scale shape
    assert_eq!(
        validate_node_name("2026"),
        Err("name reserved (date format)".to_string())
    );
}

/// `DateRooted` rejects links to multi-scale date nodes (D1): a node named
/// « 2026 » is a date node, so it may not receive a parent.
#[test]
fn date_rooted_rejects_multiscale_date_nodes() {
    let mut g: Graph<DateRooted<Multitree>, Node, ()> = Graph::new();
    g.add_node(Node::new(1, "2026"));
    g.add_node(Node::new(2, "task"));
    assert_eq!(g.link(2, 1), Err(LinkError::CannotUnrootDateNode));
    // A strict day name behaves the same (pre-existing rule).
    let mut h: Graph<DateRooted<Multitree>, Node, ()> = Graph::new();
    h.add_node(Node::new(1, "2026-01-15"));
    h.add_node(Node::new(2, "task"));
    assert_eq!(h.link(2, 1), Err(LinkError::CannotUnrootDateNode));
    // A non-date name is unaffected.
    let mut k: Graph<DateRooted<Multitree>, Node, ()> = Graph::new();
    k.add_node(Node::new(1, "2026-13-01")); // invalid date → regular node
    k.add_node(Node::new(2, "task"));
    assert!(k.link(2, 1).is_ok());
}

/// Parity between the hand-rolled multi-scale `is_date_name` (no `time`
/// dependency) and `date::scale::Stamp::parse` (D1): both must agree on every
/// scale-shape input. GEDCOM-modified names are excluded on purpose
/// (`is_date_name` recognizes scale shapes only), as are whitespace-padded
/// inputs (`Stamp::parse` trims, `is_date_name` does not).
#[cfg(feature = "dates")]
#[test]
fn is_date_name_parity_with_stamp() {
    use mirt_core::date::scale::Stamp;
    let check = |s: &str| {
        assert_eq!(
            is_date_name(s),
            Stamp::parse(s).is_some(),
            "parity mismatch on {s:?}"
        );
    };
    // Bare years: every year 0000-9999 valid; wrong shapes invalid.
    for year in 0..=9999 {
        check(&format!("{year:04}"));
    }
    for s in ["202", "20260", "20a6", "+2026", "-2026", "２０２６"] {
        check(s);
    }
    // ISO weeks: every year — W01/W52 always exist, W53 varies, W54 never.
    // Years 0..=9998 are exhaustive; year 9999 is handled below because the
    // Sunday of its W52 falls in year 10000, outside `time::Date`'s range.
    for year in 0..=9998 {
        check(&format!("{year:04}-W01"));
        check(&format!("{year:04}-W52"));
        check(&format!("{year:04}-W53"));
        check(&format!("{year:04}-W54"));
    }
    check("9999-W01");
    check("9999-W53"); // 9999 has 52 ISO weeks → both refuse
    check("9999-W54");
    // Documented boundary difference: « 9999-W52 » is a valid week shape
    // (is_date_name accepts it) but its Sunday is 10000-01-02, outside
    // `time::Date`'s ±9999 range, so Stamp::parse refuses it.
    assert!(is_date_name("9999-W52"));
    assert!(Stamp::parse("9999-W52").is_none());
    for s in [
        "2026-W3",
        "2026-W003",
        "2026-w03",
        "2026-W00",
        "2026-W3x",
        "26-W03",
        "02026-W03",
    ] {
        check(s);
    }
    // Instants.
    for s in [
        "2026-01-15T14",
        "2026-01-15T14:30",
        "2026-01-15T14:30:45",
        "2026-01-15T14:30:45.1",
        "2026-01-15T14:30:45.123456789",
        "2026-01-15t14:30",
        "2026-01-15T4:3:2",
        "2026-01-15T24:00",
        "2026-01-15T14:60",
        "2026-01-15T14:30:60",
        "2026-01-15T14:30:45.",
        "2026-01-15T14:30:45.1234567890",
        "2026-01-15T14:30.5",
        "2026-01-15T14:30:45.1.2",
        "2026-02-30T14:30",
        "2026-1-15T14:30",
        "2026-01-15 14:30",
        "2026-01-15T14:30:45:67",
    ] {
        check(s);
    }
    // Deep time.
    for s in [
        "65 Ma",
        "65Ma",
        "65 ma",
        "12 ka",
        "12ka",
        "12000 BP",
        "12000bp",
        "0 Ma",
        "-65 Ma",
        "+65 Ma",
        "abc Ma",
        "65 Ga",
        "65",
        "9999999999999999999999 Ma", // i64 overflow
    ] {
        check(s);
    }
}

/// Parity between the hand-rolled `is_date_name` (no `time` dependency)
/// and the `time`-based `date::parse_date`: both must agree on every
/// input. Covers all years for February (leap-year rule), all
/// month/day shapes for representative years, and format edge cases.
#[cfg(feature = "dates")]
#[test]
fn is_date_name_parity_with_time() {
    let check = |s: &str| {
        assert_eq!(
            is_date_name(s),
            parse_date(s).is_some(),
            "parity mismatch on {s:?}"
        );
    };
    // Every year 0000-9999: February 28/29/30 (leap-year rule, incl.
    // year 0 and century years).
    for year in 0..=9999 {
        for day in [28, 29, 30] {
            check(&format!("{year:04}-02-{day:02}"));
        }
    }
    // Representative years: every month 00-19 x day 00-39 shape.
    for year in [0, 1, 4, 100, 400, 1600, 1900, 2000, 2024, 2026, 9999] {
        for month in 0..=19 {
            for day in 0..=39 {
                check(&format!("{year:04}-{month:02}-{day:02}"));
            }
        }
    }
    // Format edge cases.
    for s in [
        "-001-01-01",
        "+001-01-01",
        "2026-1-01",
        "2026-01-1",
        "2026-01-01\n",
        " 026-01-01",
        "2026-01-01 ",
        "２０２６-01-01",
        "2026/01/01",
        "2026-01-010",
        "02026-01-01",
        "",
        "hello",
    ] {
        check(s);
    }
}

#[test]
fn link_basic_and_duplicate() {
    let mut g = graph_with(&[], &[(1, "a"), (2, "b")]);
    assert!(g.link(1, 2).is_ok());
    assert_eq!(g.link(1, 2), Err(LinkError::AlreadyExists));
    assert_eq!(g.link(2, 2), Err(LinkError::SelfLoop));
    assert_eq!(g.link(1, 3), Err(LinkError::NodeNotFound(3)));
}

#[test]
fn link_cycle_rejected() {
    let mut g = graph_with(&[], &[(1, "a"), (2, "b")]);
    g.link(1, 2).unwrap();
    assert_eq!(g.link(2, 1), Err(LinkError::Cycle));
    let mut g2 = graph_with(&[], &[(1, "a"), (2, "b"), (3, "c")]);
    g2.link(1, 2).unwrap();
    g2.link(2, 3).unwrap();
    assert_eq!(g2.link(3, 1), Err(LinkError::Cycle));
}

#[test]
fn diamond_rejected_but_cross_links_ok() {
    // 1->2, 1->3, then 2->4 and 3->4 would be a diamond
    let mut g = graph_with(&[], &[(1, "r"), (2, "a"), (3, "b"), (4, "x")]);
    g.link(1, 2).unwrap();
    g.link(1, 3).unwrap();
    g.link(2, 4).unwrap();
    assert_eq!(g.link(3, 4), Err(LinkError::Diamond));
    // cross link from an unrelated root is fine (multi-parent)
    g.add_node(node(5, "other"));
    assert!(g.link(5, 4).is_ok());
    assert_eq!(g.get(4).unwrap().parents(), vec![2, 5]);
}

#[test]
fn dag_constraints_allow_diamonds_but_not_cycles() {
    let mut g: Graph<Dag> = Graph::new();
    for (id, name) in [(1, "r"), (2, "a"), (3, "b"), (4, "x")] {
        g.add_node(node(id, name));
    }
    g.link(1, 2).unwrap();
    g.link(1, 3).unwrap();
    g.link(2, 4).unwrap();
    // diamond allowed under Dag
    assert!(g.link(3, 4).is_ok());
    assert!(g.has_diamond());
    // cycles still rejected
    assert_eq!(g.link(4, 1), Err(LinkError::Cycle));
    // multiple paths are visible to paths_between (no UniquePath bound needed)
    assert_eq!(g.paths_between(1, 4).len(), 2);
    // raw predicates stay available; strict audit is Multitree-only
    assert!(!g.has_back_edge());
}

#[test]
fn lca_plural_matches_singular_in_multitree_and_is_multiple_in_dag() {
    // strict multitree: unique LCA, plural == singular
    let g = graph_with(
        &[(1, 2), (1, 3), (2, 4), (3, 5)],
        &[(1, "r"), (2, "a"), (3, "b"), (4, "x"), (5, "y")],
    );
    assert_eq!(g.lowest_common_ancestors(4, 5), vec![1]);
    assert_eq!(g.lowest_common_ancestor(4, 5), Some(1));
    // general DAG (criss-cross): two incomparable LCAs (arXiv:2511.07965)
    let mut d: Graph<Dag> = Graph::new();
    for (id, name) in [(1, "c1"), (2, "c2"), (3, "a"), (4, "b")] {
        d.add_node(node(id, name));
    }
    d.link(1, 3).unwrap();
    d.link(1, 4).unwrap();
    d.link(2, 3).unwrap();
    d.link(2, 4).unwrap();
    assert_eq!(d.lowest_common_ancestors(3, 4), vec![1, 2]);
    // diamond: the two middle nodes share the single root as LCA
    let mut dm: Graph<Dag> = Graph::new();
    for (id, name) in [(1, "r"), (2, "a"), (3, "b"), (4, "x")] {
        dm.add_node(node(id, name));
    }
    dm.link(1, 2).unwrap();
    dm.link(1, 3).unwrap();
    dm.link(2, 4).unwrap();
    dm.link(3, 4).unwrap();
    assert_eq!(dm.lowest_common_ancestors(2, 3), vec![1]);
    assert_eq!(dm.lowest_common_ancestors(1, 4), vec![1]);
}

#[test]
fn default_graph_is_strict_multitree() {
    // `Graph` without a parameter keeps the 0.1.0 strict behaviour.
    let mut g: Graph<Multitree> = Graph::new();
    for (id, name) in [(1, "r"), (2, "a"), (3, "b"), (4, "x")] {
        g.add_node(node(id, name));
    }
    g.link(1, 2).unwrap();
    g.link(1, 3).unwrap();
    g.link(2, 4).unwrap();
    assert_eq!(g.link(3, 4), Err(LinkError::Diamond));
    assert!(g.check_invariants().is_empty());
    assert!(g.lowest_common_ancestor(2, 3).is_some());
}

#[test]
fn date_node_link_allowed_by_default() {
    // The default `Multitree` constraints are purely structural: a node
    // named like a date is an ordinary node unless `DateRooted` is used.
    let mut g = graph_with(&[], &[(1, "2020-11-10"), (2, "task")]);
    assert!(g.link(2, 1).is_ok());
}

#[test]
fn date_node_cannot_be_unrooted_under_date_rooted() {
    let mut g: Graph<DateRooted<Multitree>> = Graph::new();
    g.add_node(node(1, "2020-11-10"));
    g.add_node(node(2, "task"));
    assert_eq!(g.link(2, 1), Err(LinkError::CannotUnrootDateNode));
    // ...but linking *from* the date node is fine.
    assert!(g.link(1, 2).is_ok());
}

#[test]
fn status_and_backprop_partial() {
    // 1 -> 2 -> 3, 1 -> 4
    let mut g = graph_with(
        &[(1, 2), (2, 3), (1, 4)],
        &[(1, "r"), (2, "a"), (3, "b"), (4, "c")],
    );
    assert_eq!(g.status(1), Status::Inactive);
    g.get_mut(3).unwrap().completed = Some(100);
    assert_eq!(g.status(2), Status::InProgress);
    assert_eq!(g.status(1), Status::InProgress);
    // Backprop from 3 completes 2, but not 1 (child 4 is still open).
    let updates = g.backprop(3);
    assert_eq!(updates, vec![(2, Some(100))]);
    assert_eq!(g.status(1), Status::InProgress);
    // Completing 4 as well makes all children of 1 done -> 1 completed
    // with its first child's (2) completion time.
    g.get_mut(4).unwrap().completed = Some(200);
    let updates = g.backprop(4);
    assert_eq!(updates, vec![(1, Some(100))]);
    assert_eq!(g.status(1), Status::Completed);
}

#[test]
fn backprop_all_children_completed() {
    let mut g = graph_with(&[(1, 2), (1, 3)], &[(1, "r"), (2, "a"), (3, "b")]);
    g.get_mut(2).unwrap().completed = Some(100);
    g.get_mut(3).unwrap().completed = Some(150);
    let updates = g.backprop(2);
    assert_eq!(updates, vec![(1, Some(100))]);
    assert_eq!(g.get(1).unwrap().completed, Some(100));
    assert_eq!(g.status(1), Status::Completed);
    // uncheck one child -> parent no longer completed (but still in
    // progress, since the other child remains completed)
    g.get_mut(3).unwrap().completed = None;
    let updates = g.backprop(3);
    assert_eq!(updates, vec![(1, None)]);
    assert_eq!(g.status(1), Status::InProgress);
}

#[test]
fn descendants_and_leaves() {
    let g = graph_with(
        &[(1, 2), (2, 3), (1, 4), (5, 3)],
        &[(1, "r"), (2, "a"), (3, "b"), (4, "c"), (5, "other")],
    );
    assert_eq!(g.descendant_ids(1), vec![2, 3, 4]);
    assert_eq!(g.leaf_ids(1), vec![3, 4]);
    assert_eq!(g.ancestor_ids(3), vec![1, 2, 5]);
    assert_eq!(g.root_ids(), vec![1, 5]);
}

#[cfg(feature = "dates")]
#[test]
fn completed_on_date() {
    // 2020-11-10 12:00 local completed on 2020-11-10 (day starts 4AM)
    let day = parse_date("2020-11-10").unwrap();
    let noon_ts = date::day_bounds(&day, 0).expect("local offset available").0 + 12 * 3600;
    let mut n = node(1, "t");
    n.completed = Some(noon_ts);
    assert!(
        n.is_completed_on_date("2020-11-10", DAY_START_OFFSET_HOURS)
            .expect("local offset available")
    );
    assert!(
        !n.is_completed_on_date("2020-11-11", DAY_START_OFFSET_HOURS)
            .expect("local offset available")
    );
    // 2020-11-10 02:00 local is still "2020-11-09" for grit (day starts at 4AM)
    let two_am_ts = date::day_bounds(&day, 0).expect("local offset available").0 + 2 * 3600;
    n.completed = Some(two_am_ts);
    assert!(
        !n.is_completed_on_date("2020-11-10", DAY_START_OFFSET_HOURS)
            .expect("local offset available")
    );
    assert!(
        n.is_completed_on_date("2020-11-09", DAY_START_OFFSET_HOURS)
            .expect("local offset available")
    );
}

// Valid multitree: 1->{2,7}, 2->4, 6->3, 3->5, cross link 4->5.
// (5's parents 3 and 4 have disjoint ancestor sets {6} and {1,2} -> no diamond.)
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

#[test]
fn is_ancestor_and_paths_between() {
    let g = p1_graph();
    assert!(g.is_ancestor(1, 5));
    assert!(g.is_ancestor(4, 5));
    assert!(!g.is_ancestor(5, 1));
    assert!(!g.is_ancestor(1, 1)); // strict
    assert!(!g.is_ancestor(1, 3)); // different root trees
    // multitree: unique path between comparable nodes (Kirsh CHI'94)
    assert_eq!(g.paths_between(1, 5), vec![vec![1, 2, 4, 5]]);
    assert!(g.paths_between(3, 4).is_empty()); // incomparable
    assert_eq!(g.paths_between(2, 4), vec![vec![2, 4]]);
}

#[test]
fn lca_and_common_ancestors() {
    let g = p1_graph();
    assert_eq!(g.lowest_common_ancestor(4, 5), Some(4)); // 4 is ancestor of 5
    assert_eq!(g.lowest_common_ancestor(7, 4), Some(1));
    assert_eq!(g.lowest_common_ancestor(3, 4), None); // no common ancestor
    assert_eq!(g.lowest_common_ancestor(2, 2), Some(2));
    assert_eq!(g.common_ancestors(4, 5), vec![1, 2]);
    assert_eq!(g.common_ancestors(7, 4), vec![1]);
}

#[test]
fn depth_height_subtree_size() {
    let g = p1_graph();
    assert_eq!(g.depth(1), 0);
    assert_eq!(g.depth(2), 1);
    assert_eq!(g.depth(5), 3); // 1 -> 2 -> 4 -> 5
    assert_eq!(g.height(1), 3);
    assert_eq!(g.height(4), 1);
    assert_eq!(g.height(5), 0);
    assert_eq!(g.subtree_size(1), 5); // 1,2,4,5,7
    assert_eq!(g.subtree_size(2), 3); // 2,4,5
    assert_eq!(g.subtree_size(5), 1);
}

#[test]
fn induced_subtree_and_filter() {
    let g = p1_graph();
    let sub = g.induced_subtree(2);
    assert_eq!(sub.subtree_size(2), 3); // 2,4,5
    assert!(sub.get(1).is_none());
    // filter: keep only nodes with odd id -> sub-multitree stays valid
    let odd = g.filter(|n| n.id % 2 == 1);
    let ids = odd.all_ids();
    assert_eq!(ids, vec![1, 3, 5, 7]);
    assert!(odd.get(5).is_some_and(|n| n.parents() == vec![3])); // 4 filtered out
}

#[test]
fn duplicate_subtree_grafts_a_fresh_copy() {
    let mut g = p1_graph();
    let copy_root = g.duplicate_subtree(2, 6).expect("graft ok");
    assert!(copy_root > 7); // fresh id after max
    // copy subtree = {copy(2), copy(4), copy(5)} with same shape
    assert_eq!(g.subtree_size(copy_root), 3);
    assert_eq!(g.get(copy_root).unwrap().name, "a");
    // original untouched
    assert_eq!(g.subtree_size(2), 3);
    // graft link exists, validated
    assert!(g.has_child(6, copy_root));
    // completion state is not copied
    let mut g2 = p1_graph();
    g2.get_mut(4).unwrap().completed = Some(123);
    let c2 = g2.duplicate_subtree(2, 6).unwrap();
    let copy4 = g2
        .descendant_ids(c2)
        .into_iter()
        .find(|&d| g2.get(d).unwrap().name == "c")
        .unwrap();
    assert!(g2.get(copy4).unwrap().completed.is_none());
    // unknown parent -> NotFound error
    assert!(g2.duplicate_subtree(2, 999).is_err());
}

#[test]
fn diff_subtrees_reports_sets() {
    let g = p1_graph();
    let d = g.diff_subtrees(2, 3);
    assert_eq!(d.only_a, vec![2, 4]);
    assert_eq!(d.only_b, vec![3]);
    assert_eq!(d.edges_only_a, vec![(2, 4), (4, 5)]);
    assert_eq!(d.edges_only_b, vec![(3, 5)]);
    let same = g.diff_subtrees(2, 2);
    assert!(same.only_a.is_empty() && same.only_b.is_empty());
}

#[test]
fn topological_order_and_transitive_reduction() {
    let g = p1_graph();
    let topo = g.topological_order();
    assert_eq!(topo.len(), 7);
    // parents before children
    let pos: HashMap<NodeId, usize> = topo.iter().enumerate().map(|(i, &n)| (n, i)).collect();
    for (&id, n) in g.nodes() {
        for &c in n.children() {
            assert!(pos[&id] < pos[&c]);
        }
    }
    // multitree: transitive reduction is the identity (unique paths)
    let tr = g.transitive_reduction();
    assert_eq!(tr.all_ids(), g.all_ids());
    for (&id, n) in g.nodes() {
        let mut cs = n.children().to_vec();
        cs.sort_unstable();
        let mut cs2 = tr.get(id).unwrap().children().to_vec();
        cs2.sort_unstable();
        assert_eq!(cs, cs2);
    }
}

#[test]
fn check_invariants_healthy_and_broken() {
    let g = p1_graph();
    assert!(g.check_invariants().is_empty());
    // break it: add a dangling child manually (trait mutator — fields are
    // private since P1 chantier A1, note 116)
    let mut bad = g.clone();
    bad.get_mut(1).unwrap().add_child(999);
    assert!(bad.check_invariants().iter().any(|p| p.contains("999")));
}

#[test]
fn meld_unions_and_stays_valid() {
    // No id conflict: nodes of `other` keep their ids (documented behavior).
    let mut a = p1_graph();
    let b = graph_with(&[(10, 11)], &[(10, "x"), (11, "y")]);
    a.meld(&b).expect("meld ok");
    assert_eq!(a.all_ids().len(), 9); // 7 + 2 nodes, ids 10 and 11 kept
    assert_eq!(a.nodes()[&10].name, "x");
    assert_eq!(a.nodes()[&11].name, "y");
    assert_eq!(a.nodes()[&10].children().to_vec(), vec![11]);
    assert!(a.check_invariants().is_empty());

    // Id conflict: nodes of `other` are added with fresh ids and their
    // payload is preserved (regression: code-scanning alert #13 — the old
    // code silently mapped conflicting nodes onto unrelated existing ones,
    // dropping their payload and corrupting the union).
    let mut c = p1_graph();
    let mut d2 = Graph::new();
    d2.add_node(Node::new(1, "other-root"));
    d2.add_node(Node::new(5, "other-d"));
    let _ = d2.link(1, 5);
    c.meld(&d2)
        .expect("meld ok: conflicting nodes get fresh ids");
    assert_eq!(c.all_ids().len(), 9); // 7 + 2 fresh nodes
    // Existing nodes are untouched.
    assert_eq!(c.nodes()[&1].name, "root");
    assert_eq!(c.nodes()[&5].name, "d");
    // The conflicting nodes of `other` were added under fresh ids with
    // their payload and link preserved.
    let fresh: Vec<NodeId> = c.all_ids().into_iter().filter(|id| *id > 7).collect();
    assert_eq!(fresh.len(), 2);
    let root_copy = fresh
        .iter()
        .find(|id| c.nodes()[*id].name == "other-root")
        .unwrap();
    let d_copy = fresh
        .iter()
        .find(|id| c.nodes()[*id].name == "other-d")
        .unwrap();
    assert_eq!(c.nodes()[root_copy].children().to_vec(), vec![*d_copy]);
    assert!(c.check_invariants().is_empty());
}

#[test]
fn fast_and_dfs_hashes_invariant_under_renumbering() {
    let g = p1_graph();
    let mut h: Graph = Graph::new();
    for (&id, n) in g.nodes() {
        let mut n2 = n.clone();
        n2.id = id + 100;
        // renumber adjacency through the public trait mutators (fields are
        // private since P1 chantier A1, note 116)
        n2.clear_links();
        for &p in n.parents() {
            n2.add_parent(p + 100);
        }
        for &c in n.children() {
            n2.add_child(c + 100);
        }
        h.add_node(n2);
    }
    assert_eq!(g.canonical_hash_fast(), h.canonical_hash_fast());
    assert_eq!(g.dfs_sequence_hash(), h.dfs_sequence_hash());
    assert_eq!(g.canonical_hash(), h.canonical_hash());
}

#[test]
fn fast_and_dfs_hashes_distinguish_structures() {
    // same names, different topology: chain vs star
    let mut chain: Graph = Graph::new();
    for i in 1..=4 {
        chain.add_node(node(i, "x"));
    }
    chain.link(1, 2).unwrap();
    chain.link(2, 3).unwrap();
    chain.link(3, 4).unwrap();
    let mut star: Graph = Graph::new();
    for i in 1..=4 {
        star.add_node(node(i, "x"));
    }
    star.link(1, 2).unwrap();
    star.link(1, 3).unwrap();
    star.link(1, 4).unwrap();
    assert_ne!(chain.canonical_hash_fast(), star.canonical_hash_fast());
    assert_ne!(chain.dfs_sequence_hash(), star.dfs_sequence_hash());
    // child order must not matter
    let mut star2: Graph = Graph::new();
    for i in 1..=4 {
        star2.add_node(node(i, "x"));
    }
    star2.link(1, 4).unwrap();
    star2.link(1, 3).unwrap();
    star2.link(1, 2).unwrap();
    assert_eq!(star.canonical_hash_fast(), star2.canonical_hash_fast());
    assert_eq!(star.dfs_sequence_hash(), star2.dfs_sequence_hash());
}

#[test]
fn canonical_hash_invariant_under_renumbering() {
    let g = p1_graph();
    // same structure, ids shifted by +100
    let mut h: Graph = Graph::new();
    for (&id, n) in g.nodes() {
        let mut copy = Node::new(id + 100, n.name.clone());
        copy.alias = n.alias.clone();
        copy.created = n.created;
        copy.completed = n.completed;
        h.add_node(copy);
    }
    for (&id, n) in g.nodes() {
        for &c in n.children() {
            h.link(id + 100, c + 100).unwrap();
        }
    }
    assert_eq!(g.canonical_hash(), h.canonical_hash());
    // different structure -> different hash (change a name)
    let mut g2 = g.clone();
    g2.get_mut(2).unwrap().name = "changed".to_string();
    assert_ne!(g.canonical_hash(), g2.canonical_hash());
}

#[test]
fn generic_index_type_u32_and_u16() {
    use mirt_core::IndexType;
    let mut g: Graph<Multitree, Node<u32>, (), u32> = Graph::new();
    g.add_node(Node::new(1u32, "a"));
    g.add_node(Node::new(2u32, "b"));
    g.link(1, 2).unwrap();
    assert!(g.is_ancestor(1, 2));
    assert_eq!(g.lowest_common_ancestor(1, 2), Some(1));
    // fresh ids saturate instead of overflowing on small int types
    assert_eq!(u16::from_usize(70_000), u16::MAX);

    let mut h: Graph<Multitree, Node<u16>, (), u16> = Graph::new();
    h.add_node(Node::new(1u16, "x"));
    h.add_node(Node::new(2u16, "y"));
    h.link(1, 2).unwrap();
    assert_eq!(h.subtree_size(1), 2);
}

#[test]
fn remove_node_detaches_incident_links_and_keeps_ids_stable() {
    let mut g: Graph<Multitree, Node, i64> = Graph::new();
    for (id, name) in [(1, "root"), (2, "mid"), (3, "leaf"), (10, "other")] {
        g.add_node(node(id, name));
    }
    g.link_weighted(1, 2, 5).unwrap();
    g.link_weighted(2, 3, 7).unwrap();
    g.link_weighted(1, 10, 1).unwrap();

    let removed = g.remove_node(2).unwrap();
    assert_eq!(removed.id, 2);
    assert!(g.get(2).is_none());
    // incident links and weights are gone, on both sides
    assert_eq!(g.get(1).unwrap().children(), &[10]);
    assert!(g.get(3).unwrap().parents().is_empty());
    assert!(g.edge_weight(1, 2).is_none());
    assert!(g.edge_weight(2, 3).is_none());
    assert_eq!(g.edge_weight(1, 10), Some(&1));
    // stable ids: no renumbering, holes are kept
    assert!(g.get(3).is_some() && g.get(10).is_some());
    assert!(g.check_invariants().is_empty());
    assert!(!g.has_back_edge());
    assert!(!g.has_diamond());
    assert!(g.is_ancestor(1, 10));
    assert!(!g.is_ancestor(1, 3));
    // removing an unknown id is an error, graph untouched
    assert_eq!(g.remove_node(99), Err(LinkError::NodeNotFound(99)));
    assert_eq!(g.all_ids().len(), 3);
    // removing a root works too
    g.remove_node(1).unwrap();
    assert!(g.get(1).is_none());
    assert!(g.check_invariants().is_empty());
}

#[test]
fn compact_ids_renumbers_densely_and_remaps_links() {
    let mut g: Graph<Multitree, Node, i64> = Graph::new();
    for (id, name) in [(5, "a"), (2, "b"), (9, "c")] {
        g.add_node(node(id, name));
    }
    g.link_weighted(5, 2, 3).unwrap();
    g.link_weighted(2, 9, 4).unwrap();
    g.remove_node(5).unwrap(); // leaves a hole at 5

    let map = g.compact_ids();
    assert_eq!(map, HashMap::from([(2, 0), (9, 1)]));
    assert!(g.get(0).is_some() && g.get(1).is_some());
    assert!(g.get(2).is_none() && g.get(5).is_none() && g.get(9).is_none());
    // structure and weights remapped
    assert!(g.has_child(0, 1));
    assert!(g.is_ancestor(0, 1));
    assert_eq!(g.edge_weight(0, 1), Some(&4));
    assert_eq!(g.get(0).unwrap().children(), &[1]);
    assert_eq!(g.get(1).unwrap().parents(), &[0]);
    assert!(g.check_invariants().is_empty());
    assert!(!g.has_diamond());
    // names travel with the node
    assert_eq!(g.get(0).unwrap().name, "b");
    // compacting an empty graph is a no-op
    let mut e: Graph<Multitree, Node, i64> = Graph::new();
    assert!(e.compact_ids().is_empty());
}

#[test]
fn incremental_closure_stays_correct_across_mutations() {
    // 1->2, 1->3, 2->4 ; adding 3->4 must be a Diamond (common ancestor 1)
    let mut g: Graph = Graph::new();
    for (id, name) in [(1, "a"), (2, "b"), (3, "c"), (4, "d"), (5, "e")] {
        g.add_node(node(id, name));
    }
    g.link(1, 2).unwrap();
    g.link(1, 3).unwrap();
    g.link(2, 4).unwrap();
    assert_eq!(g.link(3, 4), Err(LinkError::Diamond)); // via common ancestor 1
    assert_eq!(g.link(4, 1), Err(LinkError::Cycle));
    g.link(3, 5).unwrap();
    g.link(2, 5).unwrap_err(); // diamond via 1 (1->2->5 and 1->3->5)
    // unlink 1->3 : 3->4 no longer a diamond (no common ancestor), but 4->1 still cycle
    g.unlink(1, 3).unwrap();
    g.link(3, 4).unwrap();
    assert_eq!(g.link(4, 1), Err(LinkError::Cycle));
    // remove_node(1): node 1 is gone
    g.remove_node(1).unwrap();
    assert_eq!(g.link(4, 1), Err(LinkError::NodeNotFound(1)));
    // remaining: 2->4, 3->4, 3->5 ; 4->2 would be a cycle (2 reaches 4)
    assert_eq!(g.link(4, 2), Err(LinkError::Cycle));
    // compact_ids keeps the closure consistent: old [2,3,4,5] -> new [0,1,2,3]
    let map = g.compact_ids();
    assert_eq!(map, HashMap::from([(2, 0), (3, 1), (4, 2), (5, 3)]));
    assert!(g.check_invariants().is_empty());
    assert_eq!(g.link(2, 0), Err(LinkError::Cycle)); // new 2 (=old 4) -> new 0 (=old 2)
    assert_eq!(g.link(2, 3), Err(LinkError::Diamond)); // 0->2 and 1->2, 1->3: common ancestor 1
}

#[test]
fn try_rebuild_closure_is_idempotent_and_keeps_checks_correct() {
    let mut g: Graph = Graph::new();
    for (id, name) in [(1, "a"), (2, "b"), (3, "c"), (4, "d")] {
        g.add_node(node(id, name));
    }
    g.link(1, 2).unwrap();
    g.link(1, 3).unwrap();
    g.link(2, 4).unwrap();
    // explicit fail-closed rebuild on a live graph: same answers as the
    // incremental closure, and idempotent (P0 MR 2 API)
    g.try_rebuild_closure().unwrap();
    g.try_rebuild_closure().unwrap();
    assert_eq!(g.link(3, 4), Err(LinkError::Diamond)); // common ancestor 1
    assert_eq!(g.link(4, 1), Err(LinkError::Cycle));
    assert!(g.check_invariants().is_empty());
}

#[test]
fn aberrant_link_inputs_are_rejected_cleanly() {
    let mut g: Graph = Graph::new();
    g.add_node(node(1, "a"));
    g.add_node(node(2, "b"));
    assert_eq!(g.link(1, 1), Err(LinkError::SelfLoop));
    assert_eq!(g.link(1, 99), Err(LinkError::NodeNotFound(99)));
    assert_eq!(g.link(99, 1), Err(LinkError::NodeNotFound(99)));
    g.link(1, 2).unwrap();
    assert_eq!(g.link(1, 2), Err(LinkError::AlreadyExists));
    assert_eq!(g.link(2, 1), Err(LinkError::Cycle)); // 1 reaches 2
    assert_eq!(g.remove_node(42), Err(LinkError::NodeNotFound(42)));
    // empty graph: every op is a clean error / no-op
    let mut e: Graph = Graph::new();
    assert_eq!(e.link(1, 2), Err(LinkError::NodeNotFound(1)));
    assert_eq!(e.remove_node(1), Err(LinkError::NodeNotFound(1)));
    assert!(e.compact_ids().is_empty());
    assert!(e.check_invariants().is_empty());
    // extreme id
    let mut h: Graph = Graph::new();
    h.add_node(node(i64::MAX, "max"));
    h.add_node(node(0, "zero"));
    h.link(0, i64::MAX).unwrap();
    assert!(h.is_ancestor(0, i64::MAX));
    assert!(h.check_invariants().is_empty());
}

#[test]
fn malformed_imports_fail_without_panicking() {
    // malformed JSON -> clean Err, no panic
    assert!(serde_json::from_str::<Graph>("not json").is_err());
    assert!(serde_json::from_str::<Graph>("{\"nodes\":").is_err());
    // missing required fields -> Err
    assert!(serde_json::from_str::<Graph>("{}").is_err());
    // wrong types -> Err
    assert!(serde_json::from_str::<Graph>(r#"{"nodes":[],"weights":{}}"#).is_err());
    // valid empty graph round-trips
    let g: Graph = Graph::new();
    let s = serde_json::to_string(&g).unwrap();
    let h: Graph = serde_json::from_str(&s).unwrap();
    assert!(h.check_invariants().is_empty());
}

/// Property test: random op sequences must keep the multitree invariants,
/// and validate_new_link must agree with on-the-fly reachability.
#[test]
fn random_op_sequences_keep_invariants_and_consistent_validation() {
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
    let mut g: Graph = Graph::new();
    let mut next_id: i64 = 1;
    for step in 0..2000 {
        let op = rng.next() % 10;
        let ids = g.all_ids();
        match op {
            0..=3 => {
                // add node
                g.add_node(node(next_id, &format!("n{next_id}")));
                next_id += 1;
            }
            4..=7 if !ids.is_empty() => {
                // random link (mostly rejected: fine)
                let a = ids[(rng.next() as usize) % ids.len()];
                let b = ids[(rng.next() as usize) % ids.len()];
                let _ = g.link(a, b);
            }
            8 if !ids.is_empty() => {
                let a = ids[(rng.next() as usize) % ids.len()];
                let b = ids[(rng.next() as usize) % ids.len()];
                let _ = g.unlink(a, b);
            }
            9 if !ids.is_empty() => {
                if rng.next().is_multiple_of(4) {
                    let _ = g.compact_ids();
                } else {
                    let a = ids[(rng.next() as usize) % ids.len()];
                    let _ = g.remove_node(a);
                }
            }
            _ => {}
        }
        assert!(
            g.check_invariants().is_empty(),
            "invariants broken at step {step}: {:?}",
            g.check_invariants()
        );
        // validation agrees with on-the-fly reachability on a sample pair
        let ids = g.all_ids();
        if ids.len() >= 2 {
            let a = ids[(rng.next() as usize) % ids.len()];
            let b = ids[(rng.next() as usize) % ids.len()];
            let expect_cycle = a != b && g.is_ancestor(b, a);
            // diamond iff some a' in {a} ∪ anc(a) reaches some b' in {b} ∪ desc(b)
            let mut b_set: std::collections::HashSet<i64> =
                g.descendant_ids(b).into_iter().collect();
            b_set.insert(b);
            let mut a_list = g.ancestor_ids(a);
            a_list.push(a);
            let expect_diamond = a != b
                && a_list
                    .iter()
                    .any(|x| g.descendant_ids(*x).iter().any(|y| b_set.contains(y)));
            match g.validate_new_link(a, b) {
                Err(LinkError::Cycle) => assert!(expect_cycle, "step {step}: {a}->{b}"),
                Err(LinkError::Diamond) => assert!(expect_diamond && !expect_cycle, "step {step}"),
                Err(LinkError::AlreadyExists) => assert!(g.has_child(a, b)),
                Err(LinkError::SelfLoop) => assert_eq!(a, b),
                Ok(()) => assert!(!expect_cycle && !expect_diamond && !g.has_child(a, b)),
                Err(other) => panic!("unexpected error {other:?} at step {step}"),
            }
        }
    }
}

// ─── Phase 4 (issue #41): enumeration & transformations ────────────────────

use mirt_core::random::random_dag;
use mirt_core::{ContractError, TopologicalSortsError, UnionError};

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
fn count_paths_known_values() {
    let g = dag_with(&[(1, 2), (2, 3), (3, 4)], 4);
    assert_eq!(g.count_paths(1, 4), 1);
    assert_eq!(g.count_paths(1, 1), 1); // length-0 path
    assert_eq!(g.count_paths(4, 1), 0); // unreachable
    assert_eq!(g.count_paths(2, 4), 1);
    assert_eq!(g.count_paths(99, 1), 0); // unknown endpoint
    assert_eq!(g.count_paths(1, 99), 0);

    // diamond DAG: two paths 1→4
    let g = dag_with(&[(1, 2), (1, 3), (2, 4), (3, 4)], 4);
    assert_eq!(g.count_paths(1, 4), 2);
    assert_eq!(g.count_paths(1, 4) as usize, g.paths_between(1, 4).len());

    // stacked diamonds: 4 paths 1→6
    let g = dag_with(
        &[
            (1, 2),
            (1, 3),
            (2, 4),
            (3, 4),
            (2, 5),
            (3, 5),
            (4, 6),
            (5, 6),
        ],
        6,
    );
    assert_eq!(g.count_paths(1, 6), 4);
}

#[test]
fn count_paths_matches_enumeration_on_random_dags() {
    for seed in 1..=5u64 {
        let g = random_dag::<i64>(8, 0.3, seed);
        let ids = g.all_ids();
        for &a in &ids {
            for &b in &ids {
                assert_eq!(
                    g.count_paths(a, b) as usize,
                    g.paths_between(a, b).len(),
                    "seed {seed} pair {a}->{b}"
                );
            }
        }
    }
}

#[test]
fn all_topological_sorts_known_values() {
    // chain: exactly one order
    let g = dag_with(&[(1, 2), (2, 3)], 3);
    let sorts = g.all_topological_sorts(10).expect("under limit");
    assert_eq!(sorts, vec![vec![1, 2, 3]]);

    // diamond DAG: two orders
    let g = dag_with(&[(1, 2), (1, 3), (2, 4), (3, 4)], 4);
    let sorts = g.all_topological_sorts(10).expect("under limit");
    assert_eq!(sorts.len(), 2);
    assert!(sorts.contains(&vec![1, 2, 3, 4]));
    assert!(sorts.contains(&vec![1, 3, 2, 4]));

    // antichain of 3: 3! = 6 orders, deterministic ascending-id enumeration
    let g = dag_with(&[], 3);
    let sorts = g.all_topological_sorts(6).expect("exactly at limit");
    assert_eq!(sorts.len(), 6);
    assert_eq!(sorts[0], vec![1, 2, 3]); // lexicographically first

    // empty graph: exactly one (empty) sort
    let g: Graph<Dag> = Graph::new();
    assert_eq!(
        g.all_topological_sorts(1).expect("under limit"),
        vec![Vec::<i64>::new()]
    );
}

#[test]
fn all_topological_sorts_limit_guard() {
    let g = dag_with(&[], 3); // 6 sorts
    assert_eq!(
        g.all_topological_sorts(5),
        Err(TopologicalSortsError::LimitExceeded { limit: 5 })
    );
    assert_eq!(
        g.all_topological_sorts(0),
        Err(TopologicalSortsError::LimitExceeded { limit: 0 })
    );
    // empty graph with limit 0 also fails (one empty sort exists)
    let g: Graph<Dag> = Graph::new();
    assert_eq!(
        g.all_topological_sorts(0),
        Err(TopologicalSortsError::LimitExceeded { limit: 0 })
    );
}

#[test]
fn all_topological_sorts_valid_on_random_dags() {
    for seed in 1..=5u64 {
        let g = random_dag::<i64>(7, 0.3, seed);
        let sorts = g.all_topological_sorts(10_000).expect("under limit");
        assert!(!sorts.is_empty());
        // distinct + each respects every edge
        let mut seen = std::collections::HashSet::new();
        for s in &sorts {
            assert!(seen.insert(s.clone()), "duplicate sort {s:?}");
            let pos: std::collections::HashMap<i64, usize> =
                s.iter().enumerate().map(|(i, &v)| (v, i)).collect();
            assert_eq!(pos.len(), g.all_ids().len());
            for &(a, b) in g.weights().keys() {
                assert!(pos[&a] < pos[&b], "seed {seed}: edge {a}->{b} violated");
            }
        }
    }
}

#[test]
fn is_antichain_known_values() {
    let g = dag_with(&[(1, 2), (2, 3), (3, 4)], 4);
    assert!(g.is_antichain(&[]));
    assert!(g.is_antichain(&[2]));
    assert!(!g.is_antichain(&[1, 3])); // comparable
    assert!(!g.is_antichain(&[4, 1])); // comparable, order-independent
    assert!(!g.is_antichain(&[99])); // unknown id

    let g = dag_with(&[(1, 2), (1, 3), (2, 4), (3, 4)], 4);
    assert!(g.is_antichain(&[2, 3])); // incomparable
    assert!(g.is_antichain(&[2, 2, 3])); // duplicates ignored
    assert!(!g.is_antichain(&[2, 4]));
    assert!(!g.is_antichain(&[1, 4]));
}

#[test]
fn contract_nodes_basic_and_self_loop_drop() {
    let mut g = dag_with(&[(1, 2), (2, 3), (1, 4)], 4);
    g.contract_nodes(1, 2).expect("valid contraction");
    assert_eq!(g.all_ids().len(), 3);
    assert!(!g.all_ids().contains(&2));
    assert!(g.has_child(1, 3)); // redirected 2→3
    assert!(g.has_child(1, 4)); // untouched
    assert_eq!(g.weights().len(), 2);

    // edge between keep and merge becomes a self-loop and is dropped
    let mut g = dag_with(&[(1, 2), (2, 3)], 3);
    g.contract_nodes(1, 2).expect("valid contraction");
    assert_eq!(g.all_ids().len(), 2);
    assert!(g.has_child(1, 3));
    assert_eq!(g.weights().len(), 1); // 1→2 dropped, 2→3 became 1→3
}

#[test]
fn contract_nodes_duplicate_edge_skipped() {
    // 1→3 and 2→3: contracting 2 into 1 redirects 2→3 onto an existing 1→3
    let mut g = dag_with(&[(1, 3), (2, 3)], 3);
    g.contract_nodes(1, 2).expect("duplicate skipped");
    assert_eq!(g.weights().len(), 1);
    assert!(g.has_child(1, 3));
}

#[test]
fn contract_nodes_cycle_creation_is_atomic_error() {
    // 2→3 and 3→1: contracting 2 into 1 would create 1→3→1
    let mut g = dag_with(&[(2, 3), (3, 1)], 3);
    let before = g.weights().len();
    let err = g.contract_nodes(1, 2).unwrap_err();
    assert_eq!(err, ContractError::InvalidLink(LinkError::Cycle));
    assert_eq!(g.weights().len(), before); // unchanged
    assert_eq!(g.all_ids().len(), 3);
}

#[test]
fn contract_nodes_diamond_creation_rejected_under_multitree() {
    // valid multitree: 1→2→3 and 1→4→5 (unique paths); contracting 5 into 3
    // would create two paths 1→3 (via 2 and via 4) → diamond
    let mut g = graph_with(
        &[(1, 2), (2, 3), (1, 4), (4, 5)],
        &[(1, "a"), (2, "b"), (3, "c"), (4, "d"), (5, "e")],
    );
    let before = g.weights().len();
    let err = g.contract_nodes(3, 5).unwrap_err();
    assert_eq!(err, ContractError::InvalidLink(LinkError::Diamond));
    assert_eq!(g.weights().len(), before); // atomic: unchanged
}

#[test]
fn contract_nodes_error_cases_and_weights() {
    let mut g = dag_with(&[(1, 2)], 2);
    assert_eq!(g.contract_nodes(1, 1), Err(ContractError::SameNode(1)));
    assert_eq!(
        g.contract_nodes(1, 99),
        Err(ContractError::NodeNotFound(99))
    );
    assert_eq!(
        g.contract_nodes(99, 1),
        Err(ContractError::NodeNotFound(99))
    );

    // weights are preserved on redirected edges
    let mut g: Graph<Dag, Node, f64> = Graph::new();
    for id in 1..=3 {
        g.add_node(node(id, &format!("n{id}")));
    }
    g.link_weighted(1, 2, 1.5).unwrap();
    g.link_weighted(2, 3, 2.5).unwrap();
    g.contract_nodes(1, 2).expect("valid contraction");
    assert_eq!(g.edge_weight(1, 3), Some(&2.5));
}

#[test]
fn union_disjoint_graphs() {
    let g1 = dag_with(&[(1, 2)], 2);
    let mut g2: Graph<Dag> = Graph::new();
    g2.add_node(node(3, "n3"));
    g2.add_node(node(4, "n4"));
    g2.link(3, 4).unwrap();
    let u = g1.union(&g2).expect("disjoint union");
    assert_eq!(u.all_ids().len(), 4);
    assert_eq!(u.weights().len(), 2);
    assert!(u.has_child(1, 2));
    assert!(u.has_child(3, 4));
    // payloads carried over
    assert_eq!(u.get(3).map(|n| n.name.as_str()), Some("n3"));
    // originals unchanged
    assert_eq!(g1.all_ids().len(), 2);
    assert_eq!(g2.all_ids().len(), 2);
    // the union of two valid multitrees... here Dag graphs; check acyclicity
    assert!(u.topological_order().len() == 4);
}

#[test]
fn union_conflict_and_weights() {
    let g1 = dag_with(&[(1, 2)], 2);
    // shares exactly node 2 with g1 (deterministic conflict)
    let mut g2: Graph<Dag> = Graph::new();
    g2.add_node(node(2, "n2"));
    g2.add_node(node(3, "n3"));
    g2.link(2, 3).unwrap();
    assert_eq!(g1.union(&g2), Err(UnionError::NodeIdConflict(2)));

    // weights preserved
    let mut a: Graph<Dag, Node, f64> = Graph::new();
    a.add_node(node(1, "a"));
    a.add_node(node(2, "b"));
    a.link_weighted(1, 2, 3.5).unwrap();
    let mut b: Graph<Dag, Node, f64> = Graph::new();
    b.add_node(node(3, "c"));
    b.add_node(node(4, "d"));
    b.link_weighted(3, 4, 1.5).unwrap();
    let u = a.union(&b).expect("disjoint union");
    assert_eq!(u.edge_weight(1, 2), Some(&3.5));
    assert_eq!(u.edge_weight(3, 4), Some(&1.5));
}

#[test]
fn union_of_multitrees_stays_valid() {
    let g1 = graph_with(&[(1, 2), (2, 3)], &[(1, "a"), (2, "b"), (3, "c")]);
    let g2 = graph_with(&[(4, 5)], &[(4, "d"), (5, "e")]);
    let u = g1.union(&g2).expect("disjoint union of multitrees");
    // strict multitree invariants still hold on the combined graph
    u.validate_global().expect("union stays a valid multitree");
    assert_eq!(u.count_paths(1, 3), 1);
    assert_eq!(u.count_paths(1, 5), 0); // no path spans both graphs
}

// ─── Dilworth (issue #41 follow-up): max antichain & min chain cover ────────

#[test]
fn max_antichain_total_chain() {
    let g = dag_with(&[(1, 2), (2, 3), (3, 4)], 4);
    let a = g.max_antichain();
    assert_eq!(a.len(), 1, "total order: largest antichain is a singleton");
    assert!(g.is_antichain(&a));
    // Dilworth dual: one single chain covers everything
    let cover = g.min_chain_cover();
    assert_eq!(cover.len(), 1);
    assert_eq!(cover[0], vec![1, 2, 3, 4]);
}

#[test]
fn max_antichain_independent_nodes() {
    let g = dag_with(&[], 4);
    let mut a = g.max_antichain();
    a.sort_unstable();
    assert_eq!(
        a,
        vec![1, 2, 3, 4],
        "no relations: everything is an antichain"
    );
    let cover = g.min_chain_cover();
    assert_eq!(cover.len(), 4, "4 singleton chains");
    assert!(cover.iter().all(|c| c.len() == 1));
}

#[test]
fn max_antichain_diamond() {
    // 1 -> {2,3} -> 4: {2,3} is the unique maximum antichain
    let g = dag_with(&[(1, 2), (1, 3), (2, 4), (3, 4)], 4);
    let mut a = g.max_antichain();
    a.sort_unstable();
    assert_eq!(a, vec![2, 3]);
    assert!(g.is_antichain(&a));
    let cover = g.min_chain_cover();
    assert_eq!(cover.len(), 2, "Dilworth: 2 chains = antichain size 2");
}

#[test]
fn max_antichain_binary_tree() {
    //       1
    //      / \
    //     2   3
    //    / \ / \
    //   4  5 6  7
    let g = dag_with(&[(1, 2), (1, 3), (2, 4), (2, 5), (3, 6), (3, 7)], 7);
    let mut a = g.max_antichain();
    a.sort_unstable();
    assert_eq!(
        a,
        vec![4, 5, 6, 7],
        "the 4 leaves form the maximum antichain"
    );
    let cover = g.min_chain_cover();
    assert_eq!(cover.len(), 4, "Dilworth: 4 chains");
    // every chain is a valid root-to-leaf path
    for chain in &cover {
        for w in chain.windows(2) {
            assert!(g.is_ancestor(w[0], w[1]), "chain step {} -> {}", w[0], w[1]);
        }
    }
}

#[test]
fn max_antichain_empty_and_singleton() {
    let empty: Graph<Dag> = Graph::new();
    assert_eq!(empty.max_antichain(), Vec::<NodeId>::new());
    assert_eq!(empty.min_chain_cover(), Vec::<Vec<NodeId>>::new());

    let single = dag_with(&[], 1);
    assert_eq!(single.max_antichain(), vec![1]);
    assert_eq!(single.min_chain_cover(), vec![vec![1]]);
}

#[test]
fn max_antichain_deterministic() {
    let g = dag_with(&[(1, 2), (1, 3), (2, 4), (3, 4), (1, 4)], 5);
    // note: 1->4 plus 1->2->4 would be a diamond under Multitree, fine under Dag
    assert_eq!(g.max_antichain(), g.max_antichain());
    assert_eq!(g.min_chain_cover(), g.min_chain_cover());
}

/// Brute-force maximum antichain size by subset enumeration (n <= 8).
fn brute_force_max_antichain_size(g: &Graph<Dag>) -> usize {
    let ids = g.all_ids();
    let n = ids.len();
    let mut best = 0;
    for mask in 0..(1u32 << n) {
        let subset: Vec<NodeId> = ids
            .iter()
            .enumerate()
            .filter(|(i, _)| mask & (1 << i) != 0)
            .map(|(_, &id)| id)
            .collect();
        if subset.len() > best && g.is_antichain(&subset) {
            best = subset.len();
        }
    }
    best
}

#[test]
fn max_antichain_matches_brute_force_on_random_dags() {
    for seed in 1..=40u64 {
        for n in 1..=8usize {
            for p in [0.2, 0.5, 0.8] {
                let g = random_dag::<i64>(n, p, seed * 1000 + n as u64);
                let expected = brute_force_max_antichain_size(&g);
                let a = g.max_antichain();
                assert_eq!(
                    a.len(),
                    expected,
                    "seed={seed} n={n} p={p}: max_antichain size {}",
                    a.len()
                );
                assert!(g.is_antichain(&a), "result must be an antichain");
                // Dilworth's theorem: min chain cover count == max antichain size
                let cover = g.min_chain_cover();
                assert_eq!(
                    cover.len(),
                    expected,
                    "seed={seed} n={n} p={p}: Dilworth duality broken"
                );
                // the cover is a partition of all nodes into valid chains
                let mut all: Vec<NodeId> = cover.iter().flatten().copied().collect();
                all.sort_unstable();
                assert_eq!(all, g.all_ids(), "cover must partition the nodes");
                for chain in &cover {
                    for w in chain.windows(2) {
                        assert!(
                            g.is_ancestor(w[0], w[1]),
                            "chain step {} -> {} must be a reachability step",
                            w[0],
                            w[1]
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn max_antichain_on_random_multitrees() {
    for seed in 1..=20u64 {
        let g = mirt_core::random::random_multitree::<i64>(12, 0.3, seed);
        let a = g.max_antichain();
        assert!(g.is_antichain(&a));
        let cover = g.min_chain_cover();
        assert_eq!(cover.len(), a.len(), "Dilworth duality on multitrees");
        let mut all: Vec<NodeId> = cover.iter().flatten().copied().collect();
        all.sort_unstable();
        assert_eq!(all, g.all_ids());
    }
}

#[test]
fn max_antichain_ignores_dangling_descendants() {
    // Incoherent graph built through the documented `get_mut` bypass (same
    // way as hand edits / unvalidated imports): node 1 has a dangling child
    // 99. `descendant_ids` includes dangling ids; Dilworth must not panic and
    // must ignore them — same result as the coherent graph 1 -> 2.
    let mut g = dag_with(&[(1, 2)], 2);
    g.get_mut(1).unwrap().add_child(99);
    let coherent = dag_with(&[(1, 2)], 2);
    assert_eq!(g.max_antichain(), coherent.max_antichain());
    assert_eq!(g.min_chain_cover(), coherent.min_chain_cover());
    assert_eq!(g.max_antichain(), vec![2]);
    assert_eq!(g.min_chain_cover(), vec![vec![1, 2]]);
}

// ─── Set operations (group A7 follow-up): intersection & difference ─────────

#[test]
fn intersection_basic() {
    // self: 1->2, 2->3, nodes {1,2,3}; other: 2->3, 3->4, nodes {2,3,4}
    let g1 = dag_with(&[(1, 2), (2, 3)], 3);
    let mut g2: Graph<Dag> = Graph::new();
    for id in [2, 3, 4] {
        g2.add_node(node(id, &format!("n{id}")));
    }
    g2.link(2, 3).unwrap();
    g2.link(3, 4).unwrap();
    let i = g1.intersection(&g2).expect("intersection");
    // common nodes: {2,3}; common links: {2->3}
    let mut ids = i.all_ids();
    ids.sort_unstable();
    assert_eq!(ids, vec![2, 3]);
    assert_eq!(i.weights().len(), 1);
    assert!(i.has_child(2, 3));
    assert!(!i.has_child(1, 2)); // 1 not in other
    // payloads come from self
    assert_eq!(i.get(2).map(|n| n.name.as_str()), Some("n2"));
    // originals unchanged
    assert_eq!(g1.all_ids().len(), 3);
    assert_eq!(g2.all_ids().len(), 3);
}

#[test]
fn intersection_disjoint_and_reflexive() {
    let g1 = dag_with(&[(1, 2)], 2);
    let mut g2: Graph<Dag> = Graph::new();
    for id in [3, 4] {
        g2.add_node(node(id, &format!("n{id}")));
    }
    g2.link(3, 4).unwrap();
    let i = g1.intersection(&g2).expect("disjoint intersection");
    assert_eq!(i.all_ids().len(), 0);
    assert_eq!(i.weights().len(), 0);

    // self ∩ self = self (structure, payloads, weights)
    let mut g: Graph<Dag, Node, f64> = Graph::new();
    g.add_node(node(1, "a"));
    g.add_node(node(2, "b"));
    g.link_weighted(1, 2, 3.5).unwrap();
    let i = g.intersection(&g).expect("reflexive intersection");
    assert_eq!(i.all_ids(), g.all_ids());
    assert_eq!(i.edge_weight(1, 2), Some(&3.5));
    assert_eq!(i.get(1).map(|n| n.name.as_str()), Some("a"));
}

#[test]
fn intersection_self_weights_win() {
    // same link in both graphs with different weights: self's weight wins
    let mut g1: Graph<Dag, Node, f64> = Graph::new();
    g1.add_node(node(1, "a"));
    g1.add_node(node(2, "b"));
    g1.link_weighted(1, 2, 1.0).unwrap();
    let mut g2: Graph<Dag, Node, f64> = Graph::new();
    g2.add_node(node(1, "a'"));
    g2.add_node(node(2, "b'"));
    g2.link_weighted(1, 2, 9.9).unwrap();
    let i = g1.intersection(&g2).expect("intersection");
    assert_eq!(i.edge_weight(1, 2), Some(&1.0));
    assert_eq!(i.get(1).map(|n| n.name.as_str()), Some("a"));
}

#[test]
fn difference_basic() {
    // self: 1->2, 2->3, nodes {1,2,3}; other: nodes {2} (no links)
    let g1 = dag_with(&[(1, 2), (2, 3)], 3);
    let mut g2: Graph<Dag> = Graph::new();
    g2.add_node(node(2, "n2"));
    let d = g1.difference(&g2).expect("difference");
    // surviving nodes: {1,3}; link 1->2 and 2->3 both lose an endpoint
    let mut ids = d.all_ids();
    ids.sort_unstable();
    assert_eq!(ids, vec![1, 3]);
    assert_eq!(d.weights().len(), 0);
}

#[test]
fn difference_disjoint_and_self() {
    let g1 = dag_with(&[(1, 2)], 2);
    let mut g2: Graph<Dag> = Graph::new();
    for id in [3, 4] {
        g2.add_node(node(id, &format!("n{id}")));
    }
    g2.link(3, 4).unwrap();
    // disjoint: difference = self
    let d = g1.difference(&g2).expect("disjoint difference");
    assert_eq!(d.all_ids(), g1.all_ids());
    assert!(d.has_child(1, 2));
    // self − self = empty
    let d = g1.difference(&g1).expect("self difference");
    assert_eq!(d.all_ids().len(), 0);
    assert_eq!(d.weights().len(), 0);
}

#[test]
fn difference_keeps_internal_links() {
    // self: 1->2, 2->3, 3->4; other removes node 2 only
    // surviving {1,3,4}: link 3->4 survives, 1->2 and 2->3 drop
    let g1 = dag_with(&[(1, 2), (2, 3), (3, 4)], 4);
    let mut g2: Graph<Dag> = Graph::new();
    g2.add_node(node(2, "n2"));
    let d = g1.difference(&g2).expect("difference");
    let mut ids = d.all_ids();
    ids.sort_unstable();
    assert_eq!(ids, vec![1, 3, 4]);
    assert!(d.has_child(3, 4));
    assert!(!d.has_child(1, 2));
    assert!(!d.has_child(2, 3));
}

/// Partition property: the NODE set of self is partitioned into
/// difference (ids absent from other) and intersection (ids present in
/// other) — disjoint, and their `union` rebuilds self's nodes. For links,
/// the exact semantics is checked: every link of self is either kept (in
/// difference or intersection, with self's weight) or explicitly dropped
/// (at least one endpoint in other and link absent from other — pendant
/// links are dropped, networkx semantics).
fn check_partition(g1: &Graph<Dag>, g2: &Graph<Dag>) {
    let d = g1.difference(g2).expect("difference");
    let i = g1.intersection(g2).expect("intersection");
    // node partition: disjoint id sets
    for id in i.all_ids() {
        assert!(!d.nodes().contains_key(&id));
        assert!(g2.nodes().contains_key(&id));
    }
    for id in d.all_ids() {
        assert!(!g2.nodes().contains_key(&id));
        assert!(g1.nodes().contains_key(&id));
    }
    // union of the two sides rebuilds self's node set exactly
    let u = d.union(&i).expect("partition union");
    let mut u_ids = u.all_ids();
    u_ids.sort_unstable();
    let mut g_ids = g1.all_ids();
    g_ids.sort_unstable();
    assert_eq!(u_ids, g_ids, "node partition must rebuild self");
    // intersection is a subgraph of both graphs
    for (&(a, b), w) in i.weights() {
        assert_eq!(g1.edge_weight(a, b), Some(w));
        assert!(g2.weights().contains_key(&(a, b)));
    }
    // difference is a subgraph of self
    for (&(a, b), w) in d.weights() {
        assert_eq!(g1.edge_weight(a, b), Some(w));
    }
    // every link of self is kept (with self's weight) or explicitly dropped
    for (&(a, b), w) in g1.weights() {
        let in_d = d.weights().contains_key(&(a, b));
        let in_i = i.weights().contains_key(&(a, b));
        if in_d || in_i {
            let kept = if in_d { &d } else { &i };
            assert_eq!(kept.edge_weight(a, b), Some(w));
        } else {
            // dropped iff at least one endpoint is in other (pendant link)
            // and the link itself is absent from other
            assert!(
                g2.nodes().contains_key(&a) || g2.nodes().contains_key(&b),
                "link {a}->{b} lost without endpoint explanation"
            );
            assert!(
                !g2.weights().contains_key(&(a, b)),
                "link {a}->{b} present in other must be in intersection"
            );
        }
    }
}

#[test]
fn set_operations_reflexive_rebuilds_self_exactly() {
    // when other == self, nothing is dropped: union(d, i) == self exactly
    let mut g1: Graph<Dag, Node, f64> = Graph::new();
    for id in 1..=3 {
        g1.add_node(node(id, &format!("n{id}")));
    }
    g1.link_weighted(1, 2, 1.5).unwrap();
    g1.link_weighted(2, 3, 2.5).unwrap();
    let d = g1.difference(&g1).expect("difference");
    let i = g1.intersection(&g1).expect("intersection");
    let u = d.union(&i).expect("union");
    assert_eq!(u.weights().len(), g1.weights().len());
    for (&(a, b), w) in g1.weights() {
        assert_eq!(u.edge_weight(a, b), Some(w));
    }
}

#[test]
fn set_operations_partition_known_cases() {
    let g1 = dag_with(&[(1, 2), (2, 3)], 3);
    let mut g2: Graph<Dag> = Graph::new();
    for id in [2, 3, 4] {
        g2.add_node(node(id, &format!("n{id}")));
    }
    g2.link(2, 3).unwrap();
    g2.link(3, 4).unwrap();
    check_partition(&g1, &g2);
    check_partition(&g1, &g1); // reflexive
    let mut g3: Graph<Dag> = Graph::new(); // disjoint ids from g1
    for id in [10, 11] {
        g3.add_node(node(id, &format!("n{id}")));
    }
    g3.link(10, 11).unwrap();
    check_partition(&g1, &g3);
}

#[test]
fn set_operations_partition_random_dags() {
    for seed in 1..=30u64 {
        for (n1, n2) in [(4, 6), (6, 4), (5, 5), (8, 3)] {
            let g1 = random_dag::<i64>(n1, 0.4, seed * 100 + n1 as u64);
            let g2 = random_dag::<i64>(n2, 0.4, seed * 100 + n2 as u64 + 7);
            check_partition(&g1, &g2);
            // determinism
            assert_eq!(
                g1.intersection(&g2).unwrap().all_ids(),
                g1.intersection(&g2).unwrap().all_ids()
            );
            assert_eq!(
                g1.difference(&g2).unwrap().all_ids(),
                g1.difference(&g2).unwrap().all_ids()
            );
        }
    }
}

// ─── Constraint classification (issue #7, "detect" part) ────────────────────

use mirt_core::ConstraintClass;

#[test]
fn classify_multitree_structures() {
    // total chain
    let g = dag_with(&[(1, 2), (2, 3), (3, 4)], 4);
    assert_eq!(g.classify_constraints(), ConstraintClass::Multitree);
    // valid multitree with a cross link (multi-parent, disjoint ancestors)
    let g = p1_graph();
    assert_eq!(g.classify_constraints(), ConstraintClass::Multitree);
    // empty and singleton
    let empty: Graph<Dag> = Graph::new();
    assert_eq!(empty.classify_constraints(), ConstraintClass::Multitree);
    let single = dag_with(&[], 1);
    assert_eq!(single.classify_constraints(), ConstraintClass::Multitree);
}

#[test]
fn classify_forest_as_multitree() {
    // forest: two disjoint chains (1 -> 2, 3 -> 4 -> 5) + one isolated node
    let links = [(1, 2), (3, 4), (4, 5)];
    let g = dag_with(&links, 6);
    assert_eq!(g.classify_constraints(), ConstraintClass::Multitree);
    // same raw node/link lists through the public raw-input classifier
    assert_eq!(
        mirt_core::classify_raw_structure(&[1, 2, 3, 4, 5, 6], &links),
        ConstraintClass::Multitree
    );
    // a forest containing a diamond still classifies as Dag …
    let g = dag_with(&[(1, 2), (1, 3), (2, 4), (3, 4), (5, 6)], 6);
    assert!(matches!(
        g.classify_constraints(),
        ConstraintClass::Dag { .. }
    ));
    // … and a forest containing a cycle classifies as Cyclic (cycle built by
    // direct payload mutation, the documented use case for classification)
    let mut g = dag_with(&[(1, 2), (3, 4)], 4);
    g.get_mut(2).unwrap().add_child(1); // 2 -> 1 closes the cycle 1->2->1
    assert!(matches!(
        g.classify_constraints(),
        ConstraintClass::Cyclic { .. }
    ));
}

#[test]
fn classify_diamond_with_witness() {
    // 1 -> {2,3} -> 4
    let g = dag_with(&[(1, 2), (1, 3), (2, 4), (3, 4)], 4);
    match g.classify_constraints() {
        ConstraintClass::Dag { diamond: (a, b) } => {
            assert!(g.is_ancestor(a, b));
            assert!(
                g.count_paths(a, b) >= 2,
                "witness ({a},{b}) must be a real diamond"
            );
        }
        other => panic!("expected Dag, got {other:?}"),
    }
    // parent-ancestor diamond: 1->2, 1->3, 2->3 (direct path + via 2)
    let g = dag_with(&[(1, 2), (1, 3), (2, 3)], 3);
    match g.classify_constraints() {
        ConstraintClass::Dag { diamond: (a, b) } => {
            assert!(g.count_paths(a, b) >= 2, "witness must be a real diamond");
        }
        other => panic!("expected Dag, got {other:?}"),
    }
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
    // Incoherent (cyclic) graph built by direct payload mutation — the
    // documented use case for classification (unvalidated data).
    let mut g = dag_with(&[(1, 2), (2, 3)], 3);
    g.get_mut(3).unwrap().add_child(1); // 3 -> 1 closes the cycle 1->2->3->1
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
    g.get_mut(1).unwrap().add_child(1); // 1 -> 1
    match g.classify_constraints() {
        ConstraintClass::Cyclic { cycle } => {
            assert_eq!(cycle, vec![1]);
        }
        other => panic!("expected Cyclic, got {other:?}"),
    }
}

#[test]
fn classify_deterministic() {
    let g = dag_with(&[(1, 2), (1, 3), (2, 4), (3, 4)], 4);
    assert_eq!(g.classify_constraints(), g.classify_constraints());
}

#[test]
fn classify_random_multitrees_are_multitree() {
    for seed in 1..=20u64 {
        let g = mirt_core::random::random_multitree::<i64>(12, 0.3, seed);
        assert_eq!(
            g.classify_constraints(),
            ConstraintClass::Multitree,
            "seed {seed}: a valid multitree must classify as Multitree"
        );
    }
}

/// Cross-check classification against the existing link validation:
/// classified Multitree must rebuild under Multitree constraints;
/// classified Dag (diamond) must FAIL Multitree construction; the diamond
/// witness must be a real diamond (count_paths >= 2).
#[test]
fn classify_random_dags_agrees_with_validation() {
    for seed in 1..=30u64 {
        for n in 2..=10usize {
            let g = random_dag::<i64>(n, 0.4, seed * 100 + n as u64);
            let mut links: Vec<(NodeId, NodeId)> = g.weights().keys().copied().collect();
            links.sort_unstable();
            match g.classify_constraints() {
                ConstraintClass::Cyclic { .. } => {
                    panic!("random_dag is acyclic by construction (seed {seed} n {n})")
                }
                ConstraintClass::Multitree => {
                    let mut m: Graph<Multitree> = Graph::new();
                    for id in g.all_ids() {
                        m.add_node(node(id, "n"));
                    }
                    for (a, b) in &links {
                        m.link(*a, *b).expect("classified Multitree must rebuild");
                    }
                }
                ConstraintClass::Dag { diamond: (a, b) } => {
                    assert!(
                        g.count_paths(a, b) >= 2,
                        "witness ({a},{b}) must be a real diamond"
                    );
                    let mut m: Graph<Multitree> = Graph::new();
                    for id in g.all_ids() {
                        m.add_node(node(id, "n"));
                    }
                    let mut rejected = false;
                    for (x, y) in &links {
                        if m.link(*x, *y).is_err() {
                            rejected = true;
                            break;
                        }
                    }
                    assert!(
                        rejected,
                        "classified Dag (seed {seed} n {n}) must fail Multitree construction"
                    );
                }
                other => panic!("unhandled ConstraintClass variant: {other:?}"),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// C3 (lot 2, note 119): SortMode coverage through the public `sort_children`
// API — modes Id, Name (natural order) and Status (rank order).
// ---------------------------------------------------------------------------

/// Children are stored in link order; `SortMode::Id` re-sorts them ascending.
#[test]
fn sort_children_mode_id() {
    let mut g = graph_with(&[(1, 3), (1, 2)], &[(1, "root"), (2, "b"), (3, "a")]);
    assert_eq!(g.get(1).unwrap().children(), vec![3, 2]); // link order
    g.sort_children(mirt_core::sort::SortMode::Id);
    assert_eq!(g.get(1).unwrap().children(), vec![2, 3]);
}

/// `SortMode::Name` orders children by natural name order — integration of
/// `natural_cmp` through the public API (digit runs compare numerically).
#[test]
fn sort_children_mode_name_natural_order() {
    let mut g = graph_with(
        &[(1, 2), (1, 3), (1, 4)],
        &[(1, "root"), (2, "n10"), (3, "n2"), (4, "n1")],
    );
    assert_eq!(g.get(1).unwrap().children(), vec![2, 3, 4]); // link order
    g.sort_children_by_name();
    // natural order: n1 < n2 < n10
    assert_eq!(g.get(1).unwrap().children(), vec![4, 3, 2]);
}

/// `SortMode::Status` orders children by rank: inactive (0) < in progress (1)
/// < completed (2), per `Graph::status` (completed node, or node with a
/// completed descendant).
#[test]
fn sort_children_mode_status() {
    let mut g: Graph = Graph::new();
    g.add_node(node(1, "root"));
    let mut done = node(4, "a-completed");
    done.completed = Some(100);
    g.add_node(done);
    g.add_node(node(3, "b-progress"));
    let mut leaf = node(5, "b2-done");
    leaf.completed = Some(200);
    g.add_node(leaf);
    g.add_node(node(2, "c-inactive"));
    // link order deliberately reverse of the expected sorted order
    g.link(1, 4).unwrap();
    g.link(1, 3).unwrap();
    g.link(1, 2).unwrap();
    g.link(3, 5).unwrap();
    assert_eq!(g.status(2), Status::Inactive);
    assert_eq!(g.status(3), Status::InProgress); // descendant 5 completed
    assert_eq!(g.status(4), Status::Completed);
    assert_eq!(g.get(1).unwrap().children(), vec![4, 3, 2]);
    g.sort_children(mirt_core::sort::SortMode::Status);
    assert_eq!(g.get(1).unwrap().children(), vec![2, 3, 4]);
}
