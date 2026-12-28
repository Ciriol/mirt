//! Criterion benchmark for the fail-closed `try_undirected` validation.
//! Run: `cargo bench --bench undirected --features petgraph-compat`.
#![allow(missing_docs)] // criterion_main! generates a main without docs
#![allow(clippy::expect_used)] // dev code (benches/examples): expect allowed — F7, MR-4
use criterion::{Criterion, criterion_group, criterion_main};
use mirt_core::{Dag, Graph, GraphBuilder, Node};

fn compact_dag(n: usize) -> Graph<Dag, Node, u64> {
    let mut builder: GraphBuilder<Dag, Node, u64> = GraphBuilder::new();
    for id in 0..n as i64 {
        builder
            .add_node(Node::new(id, format!("n{id}")))
            .expect("unique benchmark node");
    }
    for id in 0..n as i64 {
        if id + 1 < n as i64 {
            builder.link_weighted(id, id + 1, 1);
        }
        if id + 10 < n as i64 {
            builder.link_weighted(id, id + 10, 1);
        }
    }
    builder.build().expect("valid benchmark DAG")
}

fn bench_validation(c: &mut Criterion) {
    for n in [100_usize, 1_000, 5_000] {
        let graph = compact_dag(n);
        c.bench_function(&format!("try_undirected validation (n={n})"), |b| {
            b.iter(|| graph.try_undirected())
        });
    }
}

criterion_group!(benches, bench_validation);
criterion_main!(benches);
