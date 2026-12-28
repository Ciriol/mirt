//! v0.15.0 demo: declarative batch construction (`GraphBuilder`), whole-graph
//! validation (`validate_global`) and atomic transactions (`Graph::transaction`).
//!
//! Three demos:
//!   1. `GraphBuilder<Dag>` — links may reference nodes declared later;
//!      `build()` materializes the graph and validates it **fail-closed**
//!      (an invalid graph is never returned).
//!   2. Fail-closed build — a diamond under `Multitree` makes the whole
//!      `build()` fail with a structured `BuildError` (op index + witness).
//!   3. Atomic transaction — a rejected operation leaves the original graph
//!      strictly unchanged (rollback on drop); `commit_with(validate_global)`
//!      adds a whole-graph guarantee on top of the per-operation checks.
//!
//! Run with:
//! ```text
//! cargo run --example builder_demo
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)] // examples are allowed to unwrap/expect

use mirt_core::builder::GraphBuilder;
use mirt_core::constraints::{Dag, Multitree};
use mirt_core::model::Node;

fn main() {
    // 1. Batch construction: references before declaration are allowed —
    // nodes are applied first, then links, both in journal order.
    let mut b: GraphBuilder<Dag> = GraphBuilder::new();
    b.link(1, 2);
    b.link(2, 3);
    b.add_node(Node::new(1, "A")).unwrap();
    b.add_node(Node::new(2, "B")).unwrap();
    b.add_node(Node::new(3, "C")).unwrap();
    let g = b.build().unwrap(); // whole-graph validation, fail-closed
    println!(
        "batch build: {} nodes, {} links, validate_global = {:?}",
        g.all_ids().len(),
        g.weights().len(),
        g.validate_global().is_ok()
    );

    // 2. Fail-closed: a diamond under Multitree fails the whole build with
    // a structured error (offending operation index + witness).
    let mut b2: GraphBuilder<Multitree> = GraphBuilder::new();
    for (id, name) in [(1, "A"), (2, "B"), (3, "C"), (4, "D")] {
        b2.add_node(Node::new(id, name)).unwrap();
    }
    for (a, c) in [(1, 2), (1, 3), (2, 4), (3, 4)] {
        b2.link(a, c);
    }
    match b2.build() {
        Ok(_) => println!("unexpected: the diamond should have been rejected"),
        Err(e) => println!("build rejected (fail-closed): {e}"),
    }

    // 3. Atomic transaction on the batch-built graph.
    let mut g3 = g.clone();
    {
        let mut tx = g3.transaction();
        let _ = tx.link(3, 1); // cycle: rejected on the working copy
    } // dropped without commit = rollback: g3 strictly unchanged
    println!(
        "after failed transaction: {} links (unchanged)",
        g3.weights().len()
    );
    {
        let mut tx = g3.transaction();
        tx.add_node(Node::new(4, "D")).unwrap();
        tx.link(3, 4).unwrap();
        tx.commit_with(|graph| graph.validate_global()).unwrap();
    }
    println!(
        "after validated commit: {} nodes, {} links",
        g3.all_ids().len(),
        g3.weights().len()
    );
}
