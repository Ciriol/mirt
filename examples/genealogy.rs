//! Genealogical tree example: build a small family **multitree** (two parents
//! per child, no diamond), query it with the built-in algorithms, and export
//! it as Graphviz DOT through the `petgraph-compat` feature.
//!
//! Run with:
//! ```text
//! cargo run --example genealogy --features petgraph-compat
//! # then render: cargo run --example genealogy --features petgraph-compat | dot -Tsvg > family.svg
//! ```

#![allow(clippy::unwrap_used)] // examples are allowed to unwrap

use mirt_core::model::{Graph, Node, Status};
use petgraph::dot::{Config, Dot};
use petgraph::visit::NodeRef;

fn main() {
    let mut g: Graph = Graph::new();
    // paternal side: pierre & marie -> jean ; maternal side: claire & paul -> luc
    for (id, name) in [
        (1, "pierre"),
        (2, "marie"),
        (3, "jean"),
        (4, "claire"),
        (5, "paul"),
        (6, "luc"),
        (7, "anna"),
    ] {
        g.add_node(Node::new(id, name));
    }
    g.link(1, 3).unwrap(); // pierre -> jean
    g.link(2, 3).unwrap(); // marie -> jean
    g.link(4, 6).unwrap(); // claire -> luc
    g.link(5, 6).unwrap(); // paul -> luc
    g.link(3, 7).unwrap(); // jean -> anna
    g.link(6, 7).unwrap(); // luc -> anna (two parents, still a valid multitree)

    // a completed person propagates upward
    g.get_mut(3).unwrap().completed = Some(1_700_000_000);
    println!("status(jean)  = {:?}", g.status(3));
    println!("status(anna)  = {:?}", g.status(7));
    println!("backprop(3)   = {:?}", g.backprop(3));

    // queries
    println!("lca(anna, luc)      = {:?}", g.lowest_common_ancestor(7, 6));
    println!("ancestors of anna  = {:?}", g.ancestor_ids(7));
    println!("is pierre ancestor of anna? {}", g.is_ancestor(1, 7));

    // export to Graphviz DOT (petgraph algorithm running on the multitree);
    // node labels use the payload's Display (the node name)
    println!("\nDOT export:");
    let dot = Dot::with_attr_getters(
        &g,
        &[Config::NodeNoLabel, Config::EdgeNoLabel],
        &|_, _| String::new(),
        &|_, nr| format!("label = \"{}\"", nr.weight()),
    );
    println!("{dot:?}");

    // anna completed -> her own status is Completed (leaf), and the
    // completion would backpropagate to jean and luc
    g.get_mut(7).unwrap().completed = Some(1_750_000_000);
    assert_eq!(g.status(7), Status::Completed);
    println!("backprop(7) = {:?}", g.backprop(7));
}
