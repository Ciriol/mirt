//! Workload binary for hyperfine: build a full binary tree of `n` nodes, run
//! 100k LCA queries, then one canonical_hash_fast. Prints timings per phase.
//!
//! Usage:
//! ```text
//! cargo build --release --example bench_graph
//! # baseline (default i64), by graph size:
//! hyperfine -N -w 1 -r 5 -L n 100,300,1000 './target/release/examples/bench_graph {n} i64'
//! # by node-id type at n=1000:
//! hyperfine -N -w 1 -r 5 -L t u16,u32,u64,i64 './target/release/examples/bench_graph 1000 {t}'
//! ```

#![allow(clippy::unwrap_used)]

use std::time::Instant;

use mirt_core::Multitree;
use mirt_core::index::IndexType;
use mirt_core::model::{Graph, Node};

fn run<Ix: IndexType>(n: usize) {
    let t0 = Instant::now();
    let mut g: Graph<Multitree, Node<Ix>, (), Ix> = Graph::new();
    for id in 1..=n {
        g.add_node(Node::new(Ix::from_usize(id), "x"));
    }
    for id in 1..=n {
        let (l, r) = (2 * id, 2 * id + 1);
        if l <= n {
            g.link(Ix::from_usize(id), Ix::from_usize(l)).unwrap();
        }
        if r <= n {
            g.link(Ix::from_usize(id), Ix::from_usize(r)).unwrap();
        }
    }
    let build = t0.elapsed();

    let t1 = Instant::now();
    let mut acc = 0u64;
    for i in 0..100_000u64 {
        let a = Ix::from_usize((i % n as u64 + 1) as usize);
        let b = Ix::from_usize(((i * 7919) % n as u64 + 1) as usize);
        acc += g
            .lowest_common_ancestor(a, b)
            .map(|x| x.to_usize() as u64)
            .unwrap_or(0);
    }
    let queries = t1.elapsed();

    let t2 = Instant::now();
    let h = g.canonical_hash_fast();
    let hash = t2.elapsed();

    println!("n={n} build={build:?} lca100k={queries:?} hash_fast={hash:?} h={h} acc={acc}");
}

fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(1000);
    let which = std::env::args().nth(2).unwrap_or_else(|| "i64".to_string());
    match which.as_str() {
        "u16" => run::<u16>(n),
        "u32" => run::<u32>(n),
        "u64" => run::<u64>(n),
        "i64" => run::<i64>(n),
        other => eprintln!("unknown id type: {other} (use u16|u32|u64|i64)"),
    }
}
