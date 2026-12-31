//! Bench domain: new_ops
//!
//! Extrait de benches/bench.rs (refactor 2026-12-31) — noms de benchs inchangés.

use criterion::Criterion;
use mirt_core::Node;
use mirt_core::random::random_dag;

pub fn bench_new_ops(c: &mut Criterion) {
    // Shared DAG built once (random_dag validates every link, ~1 ms/link at
    // n=1000 — too slow to rebuild at bench registration time).
    use std::sync::OnceLock;
    fn dag500() -> &'static mirt_core::model::Graph<mirt_core::Dag, Node, (), i64> {
        static G: OnceLock<mirt_core::model::Graph<mirt_core::Dag, Node, (), i64>> =
            OnceLock::new();
        G.get_or_init(|| random_dag::<i64>(500, 0.05, 42))
    }
    // remove_node x50 on a fresh clone each iteration (stable ids, holes kept)
    c.bench_function("remove_node x50 (n=500 DAG)", |b| {
        b.iter(|| {
            let mut g = dag500().clone();
            for k in 0..50i64 {
                let _ = g.remove_node(k * 10 + 5);
            }
            g
        })
    });
    // dag_longest_path O(V+E) on an unweighted DAG (unit costs = longest chain)
    c.bench_function("dag_longest_path (n=500 DAG, unit cost)", |b| {
        b.iter(|| dag500().dag_longest_path(Some(0), |_, _| 1.0))
    });
    c.bench_function("dag_longest_path global (n=500 DAG)", |b| {
        b.iter(|| dag500().dag_longest_path(None, |_, _| 1.0))
    });
    c.bench_function("dag_longest_path_length (n=500 DAG)", |b| {
        b.iter(|| dag500().dag_longest_path_length(Some(0), |_, _| 1.0))
    });
    // weighted variant reading stored weights directly (no cost closure)
    fn dag500w() -> &'static mirt_core::model::Graph<mirt_core::Dag, Node, f64> {
        static G: OnceLock<mirt_core::model::Graph<mirt_core::Dag, Node, f64>> = OnceLock::new();
        G.get_or_init(|| {
            let src = random_dag::<i64>(500, 0.05, 42);
            let mut g: mirt_core::model::Graph<mirt_core::Dag, Node, f64> =
                mirt_core::model::Graph::new();
            for id in src.all_ids() {
                g.add_node(Node::new(id, format!("n{id}")));
            }
            let mut w = 0.0f64;
            for id in src.all_ids() {
                for &c in src.children(id) {
                    w = (w * 1.1 + 0.7) % 9.0 - 4.0;
                    g.link_weighted(id, c, w).expect("forward link ok");
                }
            }
            g
        })
    }
    c.bench_function("dag_longest_path_weighted (n=500 DAG f64)", |b| {
        b.iter(|| dag500w().dag_longest_path_weighted(Some(0)))
    });
}
