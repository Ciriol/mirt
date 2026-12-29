//! Loop export demo — scheduling the independent loops of a CFG on a
//! compute cluster with mirt-core.
//!
//! Pipeline (SCC via petgraph, a dev-dependency):
//! raw (cyclic) CFG -> petgraph SCC condensation
//! (`demos::loops`) -> fail-closed import into
//! `Graph<Dag, PayloadNode<LoopInfo>, f64>` via `GraphBuilder` -> mirt
//! queries for the schedule:
//!
//! - `max_antichain` / `is_antichain`: largest batch of loops with no
//!   dependency path between them — exportable in parallel;
//! - `min_chain_cover`: minimum number of sequential waves (makespan);
//! - `dag_longest_path_weighted`: critical path (lower bound on time);
//! - `immediate_dominators`: loops pinned on the same compute node.
//!
//! Usage: `cargo run --example loop_export --all-features`
//! The output is deterministic (sorted ids, deterministic mirt queries).

#![allow(clippy::unwrap_used)] // examples are allowed to unwrap (F7, MR-4): the shared `demos` module carries pre-existing unwraps

mod demos;

use demos::loops::{LoopInfo, cfg_to_loop_graph, condensation, demo_cfg, demo_loop_info};
use mirt_core::constraints::Dag;
use mirt_core::model::{ConstraintClass, Graph, NodeId, PayloadNode};
use std::process::ExitCode;

/// The mirt graph of the demo: one node per SCC, edge weights = FLOPs.
type LoopGraph = Graph<Dag, PayloadNode<LoopInfo>, f64>;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("loop_export: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cfg = demo_cfg();
    let (sccs, dag_edges) = condensation(&cfg);
    let g: LoopGraph = cfg_to_loop_graph(&cfg, &demo_loop_info())?;

    // 1. the loops: SCCs of the raw (cyclic) CFG
    println!(
        "== Loops (SCCs of the raw CFG, {} components) ==",
        sccs.len()
    );
    for comp in &sccs {
        let Some(&rep) = comp.first() else {
            continue;
        };
        let members = comp
            .iter()
            .map(NodeId::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let shared = g
            .get(rep)
            .map(|n| n.payload().has_shared_writes)
            .unwrap_or(false);
        println!("  [{members}] {}", describe(&g, rep, shared));
    }

    // 2. the condensation DAG imported into mirt
    println!("\n== Condensation DAG ({} links) ==", dag_edges.len());
    for &(a, b) in &dag_edges {
        println!("  {a} -> {b}");
    }
    match g.classify_constraints() {
        ConstraintClass::Multitree => println!("class: Multitree (no cycle, no diamond)"),
        ConstraintClass::Dag { diamond: (a, b) } => {
            println!("class: Dag (acyclic; diamond witness {a} -> {b})");
        }
        ConstraintClass::Cyclic { cycle } => {
            println!("class: Cyclic {cycle:?} (outside mirt's perimeter)");
        }
        _ => println!("class: <unknown variant>"),
    }

    // 3. the maximum parallel batch
    let batch = g.max_antichain();
    println!("\n== Maximum parallel batch (max_antichain) ==");
    println!("  verified by is_antichain: {}", g.is_antichain(&batch));
    for &id in &batch {
        let shared = g
            .get(id)
            .map(|n| n.payload().has_shared_writes)
            .unwrap_or(false);
        println!("  loop {id}: {}", describe(&g, id, shared));
    }

    // 4. the minimum number of sequential waves (makespan)
    let waves = g.min_chain_cover();
    println!(
        "\n== Sequential waves (min_chain_cover): {} ==",
        waves.len()
    );
    for (i, wave) in waves.iter().enumerate() {
        let labels = wave
            .iter()
            .map(|&id| label_of(&g, id))
            .collect::<Vec<_>>()
            .join(" -> ");
        println!("  wave {}: {labels}", i + 1);
    }

    // 5. the critical path (lower bound on the total cluster time)
    println!("\n== Critical path (dag_longest_path_weighted) ==");
    match g.dag_longest_path_weighted(None) {
        Some((path, total)) => {
            let labels = path
                .iter()
                .map(|&id| label_of(&g, id))
                .collect::<Vec<_>>()
                .join(" -> ");
            println!("  {labels}");
            println!("  total: {total:.3e} FLOPs (lower bound on cluster time)");
        }
        None => println!("  <empty graph>"),
    }

    // 6. the loops pinned on the same compute node (dominators)
    let idom = g.immediate_dominators(1);
    println!("\n== Immediate dominators from entry (pinned loops) ==");
    let mut ids: Vec<NodeId> = idom.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        if let Some(&dom) = idom.get(&id) {
            println!(
                "  idom({}) = {} ({})",
                label_of(&g, id),
                dom,
                label_of(&g, dom)
            );
        }
    }
    Ok(())
}

/// `label (id, X FLOPs)` for a component, with a shared-writes warning.
fn describe(g: &LoopGraph, id: NodeId, shared: bool) -> String {
    let base = match g.get(id) {
        Some(node) => format!(
            "{} (id {id}, {:.3e} FLOPs)",
            node.payload().label,
            node.payload().flops
        ),
        None => format!("<unknown> (id {id})"),
    };
    if shared {
        format!("{base} WARNING: shared writes - data dependency, serialize or replicate")
    } else {
        base
    }
}

/// The payload label of a component, or `?` if absent.
fn label_of(g: &LoopGraph, id: NodeId) -> &str {
    g.get(id).map_or("?", |n| n.payload().label.as_str())
}
