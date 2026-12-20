//! Task-plan example (the grit-rs use case): a date node roots a
//! `DateRooted<Multitree>` graph of tasks and subtasks with completion
//! statuses; queries (status backprop, ancestors) + styled SVG image.
//!
//! Run with:
//! ```text
//! cargo run --example tasks
//! # writes docs/assets/tasks.svg
//! ```

#![allow(clippy::unwrap_used)] // examples are allowed to unwrap

#[path = "demos/mod.rs"]
mod demos;

use mirt_core::Multitree;
use mirt_core::constraints::DateRooted;
use mirt_core::model::Graph;

fn main() {
    let mut g: Graph<DateRooted<Multitree>> = demos::tasks();

    for id in g.all_ids() {
        let n = g.get(id).unwrap();
        println!("{:>2} {:<28} status={:?}", id, n.to_string(), g.status(id));
    }
    println!("\nbackprop(2) = {:?}", g.backprop(2));
    println!("ancestors of 'crates.io' = {:?}", g.ancestor_ids(6));
    println!(
        "lca(changelog, publier) = {:?}",
        g.lowest_common_ancestor(3, 5)
    );
    println!(
        "is date node rooted? link(8 -> 1) rejected: {:?}",
        g.link(8, 1)
    );

    demos::write_svg(
        &g,
        "Plan de tâches du 2026-12-20 (DateRooted<Multitree>)",
        "docs/assets/tasks.svg",
    );
}
