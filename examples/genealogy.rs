//! Genealogical tree example: build a small family **multitree** (two parents
//! per child, no diamond), query it with the built-in algorithms, and export
//! it as Graphviz DOT through the `petgraph-compat` feature plus a styled SVG
//! image (hand-rolled, no graphviz needed).
//!
//! Run with:
//! ```text
//! cargo run --example genealogy --features petgraph-compat
//! # DOT on stdout; also writes docs/assets/genealogy.svg
//! ```

#![allow(clippy::unwrap_used)] // examples are allowed to unwrap

#[path = "demos/mod.rs"]
mod demos;

use mirt_core::model::{Graph, Status};
use petgraph::dot::{Config, Dot};
use petgraph::visit::NodeRef;

fn main() {
    let mut g: Graph = demos::genealogy();

    // queries
    println!("status(jean)  = {:?}", g.status(3));
    println!("status(anna)  = {:?}", g.status(7));
    println!("backprop(3)   = {:?}", g.backprop(3));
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

    g.update_payload(7, Clone::clone, |n| n.completed = Some(1_750_000_000))
        .unwrap();
    assert_eq!(g.status(7), Status::Completed);
    println!("backprop(7) = {:?}", g.backprop(7));

    // styled SVG image for the README / docs — layout by DFS pre-order so
    // family branches stay contiguous and links don't cross
    demos::write_svg(
        &g,
        "Arbre généalogique (multitree)",
        "docs/assets/genealogy.svg",
    );
}
