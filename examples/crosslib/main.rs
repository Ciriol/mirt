//! Cross-library benchmark harness (hyperfine wall-clock comparisons).
//!
//! Compares mirt-core against petgraph (vec `Graph` and `StableGraph`) on
//! identical graphs and identical workloads, so the methodology can be
//! inspected and re-run by anyone. Python libraries (rustworkx, networkx)
//! are driven by the companion script `rx_nx.py` in this directory — see
//! `README.md` (English) / `README.fr.md` (français) for the full method,
//! commands and caveats. Measured results are published on the wiki
//! (Benchmarks page, "Cross-library comparison" sections).
//!
//! Usage (from the repository root):
//! ```text
//! # 1. generate the shared edge list once (same graph for every library):
//! cargo run --release --features petgraph-compat --example crosslib -- emit-edges > edges.txt
//! #    (dense variant: DAGBENCH_P=0.03 ... emit-edges > edges_dense.txt)
//!
//! # 2. run workloads (30 reps per process; wrap with hyperfine to compare):
//! cargo run --release --features petgraph-compat --example crosslib -- mirt build30
//! cargo run --release --features petgraph-compat --example crosslib -- petgraph build30
//! cargo run --release --features petgraph-compat --example crosslib -- petgraph-vec build30
//! #    edges file: 3rd arg, or $DAGBENCH_EDGES, or ./edges.txt
//!
//! # 3. python libraries:
//! python3 examples/crosslib/rx_nx.py rustworkx build30 edges.txt
//! python3 examples/crosslib/rx_nx.py networkx build30 edges.txt
//!
//! # unchecked variant (mirt without constraint validation): build the same
//! # example with the `unchecked` feature into a SEPARATE target dir:
//! CARGO_TARGET_DIR=target/unchecked cargo build --release \
//!   --features "petgraph-compat unchecked" --example crosslib
//! ```
//!
//! Libraries: `mirt` (validated link-by-link), `mirt-builder` (`GraphBuilder`
//! fail-closed batch build), `petgraph` (StableGraph), `petgraph-vec`
//! (classic vec `Graph`).
//! Modes: `emit-edges`, `build30`, `build30_rev` (reversed edge order),
//! `fair30` (build + toposort + export x30), `lp30` (global longest path,
//! unit costs), `dij30` (dijkstra from node 0, stored weights), `rm30`
//! (clone + remove 100 nodes; mirt and petgraph-stable only), `vg30`
//! (mirt-only `validate_global` x30).
//!
//! Every mode prints a functional checksum on stdout: checksums must match
//! across libraries for a given graph — timings are only comparable when
//! the checksums agree.

#![allow(clippy::unwrap_used)] // benchmark harness: examples may unwrap
#![allow(clippy::expect_used)] // dev code (benches/examples): expect allowed — F7, MR-4
use mirt_core::builder::GraphBuilder;
use mirt_core::constraints::Dag;
use mirt_core::model::{Graph, Node};
use petgraph::algo::{dijkstra, toposort};
use petgraph::dot::{Config, Dot};
use petgraph::graph::{Graph as VecGraph, NodeIndex};
use petgraph::stable_graph::StableGraph;
use std::collections::HashMap;

const N: i64 = 1000;
const SEED: u64 = 42;

type Es = [(i64, i64, u32)];
type MirtGraph = Graph<Dag, Node, f64>;

// ---------------------------------------------------------------------------
// Shared graph generator (mirrored exactly in rx_nx.py)
// ---------------------------------------------------------------------------

struct Xorshift64(u64);

impl Xorshift64 {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn next_f64(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn density() -> f64 {
    std::env::var("DAGBENCH_P")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.003)
}

/// xorshift64 seed=42, n=1000, forward edges (i<j), integer weights [1,100].
fn generate_edges() -> Vec<(i64, i64, u32)> {
    let p = density();
    let mut rng = Xorshift64(SEED);
    let mut out = Vec::new();
    for i in 0..N {
        for j in (i + 1)..N {
            if rng.next_f64() < p {
                let w = 1 + (rng.next() % 100) as u32;
                out.push((i, j, w));
            }
        }
    }
    out
}

fn edges_path(arg: Option<String>) -> String {
    arg.or_else(|| std::env::var("DAGBENCH_EDGES").ok())
        .unwrap_or_else(|| "edges.txt".to_string())
}

fn load_edges(path: &str) -> Vec<(i64, i64, u32)> {
    let content = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!(
            "cannot read edges file '{path}': {e}\n\
             generate it first: crosslib emit-edges > edges.txt"
        );
        std::process::exit(2);
    });
    content
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let mut it = l.split_whitespace();
            let a = it.next().unwrap().parse().unwrap();
            let b = it.next().unwrap().parse().unwrap();
            let w = it.next().unwrap().parse().unwrap();
            (a, b, w)
        })
        .collect()
}

/// Peak RSS (VmHWM) in KiB, from /proc/self/status (Linux).
fn peak_rss_kib() -> u64 {
    if let Ok(s) = std::fs::read_to_string("/proc/self/status") {
        for line in s.lines() {
            if let Some(rest) = line.strip_prefix("VmHWM:") {
                let kb = rest.trim().trim_end_matches("kB").trim();
                return kb.parse().unwrap_or(0);
            }
        }
    }
    0
}

// ---------------------------------------------------------------------------
// mirt workloads
// ---------------------------------------------------------------------------

fn mirt_build(es: &Es, use_builder: bool) -> MirtGraph {
    if use_builder {
        let mut b: GraphBuilder<Dag, Node, f64> = GraphBuilder::new();
        for i in 0..N {
            b.add_node(Node::new(i, format!("n{i}"))).unwrap();
        }
        for &(a, c, w) in es {
            b.link_weighted(a, c, w as f64);
        }
        b.build().expect("fail-closed build of a valid DAG")
    } else {
        let mut g: MirtGraph = Graph::new();
        for i in 0..N {
            g.add_node(Node::new(i, format!("n{i}")));
        }
        for &(a, b, w) in es {
            g.link_weighted(a, b, w as f64)
                .expect("forward edges never fail");
        }
        g
    }
}

fn run_mirt(es: &Es, mode: &str, use_builder: bool) {
    let reversed: Vec<(i64, i64, u32)> = es.iter().rev().copied().collect();
    match mode {
        "build30" => {
            let mut last = 0usize;
            for _ in 0..30 {
                last = mirt_build(es, use_builder).all_ids().len();
            }
            println!("checksum nodes={last}");
        }
        "build30_rev" => {
            let mut last = 0usize;
            for _ in 0..30 {
                last = mirt_build(&reversed, use_builder).all_ids().len();
            }
            println!("checksum nodes={last}");
        }
        "fair30" => {
            // build + toposort + export (DOT) x30 — the "fair" workload of
            // the v0.10.0 cross-lib round.
            let mut checksum = 0usize;
            for _ in 0..30 {
                let g = mirt_build(es, use_builder);
                checksum = g.topological_order().len() + g.to_dot().len();
            }
            println!("checksum topo+dot={checksum}");
        }
        "lp30" => {
            // global longest path, unit costs, 30 reps on one built graph
            let g = mirt_build(es, use_builder);
            let mut checksum = String::new();
            for _ in 0..30 {
                let (path, cost) = g.dag_longest_path(None, |_, _| 1.0).unwrap();
                checksum = format!("len={} cost={cost}", path.len());
            }
            println!("checksum lp {checksum}");
        }
        "dij30" => {
            // dijkstra from node 0, stored weights, 30 reps
            let g = mirt_build(es, use_builder);
            let mut checksum = String::new();
            for _ in 0..30 {
                let sp = g.dijkstra(0, None, |a, b| {
                    g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY)
                });
                let sum: u64 = sp.dist.values().map(|&d| d as u64).sum();
                checksum = format!("reachable={} distsum={sum}", sp.dist.len());
            }
            println!("checksum dij {checksum}");
        }
        "rm30" => {
            // 30 reps of (clone + remove nodes 999..900 descending)
            let g = mirt_build(es, use_builder);
            let mut last = 0usize;
            for _ in 0..30 {
                let mut c = g.clone();
                for id in (900..N).rev() {
                    c.remove_node(id).expect("node exists");
                }
                last = c.all_ids().len();
            }
            println!("checksum rm nodes={last}");
        }
        "vg30" => {
            // mirt-only info: validate_global x30 on one built graph
            let g = mirt_build(es, use_builder);
            let mut ok = 0usize;
            for _ in 0..30 {
                if g.validate_global().is_ok() {
                    ok += 1;
                }
            }
            println!("checksum vg ok={ok}/30");
        }
        other => {
            eprintln!("unknown mode '{other}' for mirt");
            std::process::exit(2);
        }
    }
}

// ---------------------------------------------------------------------------
// petgraph workloads
// ---------------------------------------------------------------------------

fn ix(i: i64) -> NodeIndex {
    NodeIndex::new(i as usize)
}

fn pg_stable_build(es: &Es) -> StableGraph<(), u32> {
    let mut g: StableGraph<(), u32> = StableGraph::new();
    for _ in 0..N {
        g.add_node(());
    }
    for &(a, b, w) in es {
        g.add_edge(ix(a), ix(b), w);
    }
    g
}

fn pg_vec_build(es: &Es) -> VecGraph<(), u32> {
    let mut g: VecGraph<(), u32> = VecGraph::new();
    for _ in 0..N {
        g.add_node(());
    }
    for &(a, b, w) in es {
        g.add_edge(ix(a), ix(b), w);
    }
    g
}

/// Manual global longest path (unit costs): toposort + DP — petgraph has no
/// built-in DAG longest path, so this is the reference implementation used
/// in the earlier cross-lib rounds. `neighbors` abstracts over the graph type.
fn pg_longest_path(
    order: &[NodeIndex],
    neighbors: impl Fn(NodeIndex) -> Vec<NodeIndex>,
) -> (usize, u64) {
    let mut dist: HashMap<NodeIndex, u64> = HashMap::new();
    let mut pred: HashMap<NodeIndex, NodeIndex> = HashMap::new();
    for &v in order {
        dist.entry(v).or_insert(0);
    }
    for &u in order {
        let du = dist[&u];
        for v in neighbors(u) {
            let nd = du + 1;
            if nd > *dist.get(&v).unwrap_or(&0) {
                dist.insert(v, nd);
                pred.insert(v, u);
            }
        }
    }
    let (&best, &d) = dist.iter().max_by_key(|(_, d)| *d).expect("non-empty");
    let mut path = vec![best];
    let mut cur = best;
    while let Some(&p) = pred.get(&cur) {
        path.push(p);
        cur = p;
    }
    (path.len(), d)
}

fn run_petgraph(es: &Es, mode: &str, stable: bool) {
    let reversed: Vec<(i64, i64, u32)> = es.iter().rev().copied().collect();
    // Build once per mode family; vec Graph cannot remove nodes (indices
    // shift), so rm30 is StableGraph-only.
    match (stable, mode) {
        (true, "rm30") => {
            let g = pg_stable_build(es);
            let mut last = 0usize;
            for _ in 0..30 {
                let mut c = g.clone();
                for i in (900..N).rev() {
                    c.remove_node(ix(i));
                }
                last = c.node_count();
            }
            println!("checksum rm nodes={last}");
        }
        (_, "build30") | (_, "build30_rev") => {
            let edges = if mode == "build30_rev" { &reversed } else { es };
            let mut last = 0usize;
            for _ in 0..30 {
                last = if stable {
                    pg_stable_build(edges).node_count()
                } else {
                    pg_vec_build(edges).node_count()
                };
            }
            println!("checksum nodes={last}");
        }
        (_, "fair30") => {
            let mut checksum = 0usize;
            for _ in 0..30 {
                if stable {
                    let g = pg_stable_build(es);
                    let order = toposort(&g, None).expect("DAG");
                    let dot = format!("{:?}", Dot::with_config(&g, &[Config::EdgeNoLabel]));
                    checksum = order.len() + dot.len();
                } else {
                    let g = pg_vec_build(es);
                    let order = toposort(&g, None).expect("DAG");
                    let dot = format!("{:?}", Dot::with_config(&g, &[Config::EdgeNoLabel]));
                    checksum = order.len() + dot.len();
                }
            }
            println!("checksum topo+dot={checksum}");
        }
        (_, "lp30") => {
            // build ONCE, then 30 reps of the query (toposort + DP)
            let mut checksum = String::new();
            if stable {
                let g = pg_stable_build(es);
                for _ in 0..30 {
                    let order = toposort(&g, None).expect("DAG");
                    let (len, cost) = pg_longest_path(&order, |u| g.neighbors(u).collect());
                    checksum = format!("len={len} cost={cost}");
                }
            } else {
                let g = pg_vec_build(es);
                for _ in 0..30 {
                    let order = toposort(&g, None).expect("DAG");
                    let (len, cost) = pg_longest_path(&order, |u| g.neighbors(u).collect());
                    checksum = format!("len={len} cost={cost}");
                }
            }
            println!("checksum lp {checksum}");
        }
        (_, "dij30") => {
            // build ONCE, then 30 reps of the query
            let mut checksum = String::new();
            if stable {
                let g = pg_stable_build(es);
                for _ in 0..30 {
                    let dist = dijkstra(&g, ix(0), None, |e| *e.weight());
                    let sum: u64 = dist.values().map(|&d| d as u64).sum();
                    checksum = format!("reachable={} distsum={sum}", dist.len());
                }
            } else {
                let g = pg_vec_build(es);
                for _ in 0..30 {
                    let dist = dijkstra(&g, ix(0), None, |e| *e.weight());
                    let sum: u64 = dist.values().map(|&d| d as u64).sum();
                    checksum = format!("reachable={} distsum={sum}", dist.len());
                }
            }
            println!("checksum dij {checksum}");
        }
        (_, other) => {
            eprintln!("unknown mode '{other}' for petgraph (stable={stable})");
            std::process::exit(2);
        }
    }
}

// ---------------------------------------------------------------------------
// entry point
// ---------------------------------------------------------------------------

fn main() {
    let mut args = std::env::args().skip(1);
    let first = args.next().unwrap_or_else(|| {
        eprintln!("usage: crosslib <mirt|mirt-builder|petgraph|petgraph-vec> <mode> [edges_file]");
        eprintln!("       crosslib emit-edges > edges.txt");
        std::process::exit(2);
    });

    if first == "emit-edges" {
        // writes the shared edge list to stdout (one "origin dest weight"
        // per line); density via $DAGBENCH_P (default 0.003)
        let edges = generate_edges();
        for (a, b, w) in &edges {
            println!("{a} {b} {w}");
        }
        eprintln!("emitted {} edges (n={N}, p={})", edges.len(), density());
        return;
    }

    let lib = first;
    let mode = args.next().unwrap_or_else(|| {
        eprintln!("usage: crosslib <lib> <mode> [edges_file]");
        std::process::exit(2);
    });
    let path_arg = args.next();

    let path = edges_path(path_arg);
    let es = load_edges(&path);
    eprintln!("graph: n={N} edges={} file={path}", es.len());

    match lib.as_str() {
        "mirt" => run_mirt(&es, &mode, false),
        "mirt-builder" => run_mirt(&es, &mode, true),
        "petgraph" => run_petgraph(&es, &mode, true),
        "petgraph-vec" => run_petgraph(&es, &mode, false),
        other => {
            eprintln!("unknown lib '{other}'");
            std::process::exit(2);
        }
    }
    eprintln!("rss_kib={}", peak_rss_kib());
}
