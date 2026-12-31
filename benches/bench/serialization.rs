//! Batch perfs sérialisation : writers `to_node_link_json` / `to_graphml` /
//!
//! Extrait de benches/bench.rs (refactor 2026-12-31) — noms de benchs inchangés.

use criterion::Criterion;
use mirt_core::Node;
use mirt_core::random::random_dag;

/// Batch perfs sérialisation : writers `to_node_link_json` / `to_graphml` /
/// `to_dot` et readers `from_node_link_json` / `from_graphml` (round-trip).
/// Lancer : `cargo bench --features node-link-json,graphml -- serialization`.
pub fn bench_serialization(c: &mut Criterion) {
    use mirt_core::constraints::Dag;
    use mirt_core::model::Graph;
    use std::sync::OnceLock;

    type Dag1000 = Graph<Dag, Node, (), i64>;

    fn dag1000() -> &'static Dag1000 {
        static G: OnceLock<Dag1000> = OnceLock::new();
        G.get_or_init(|| random_dag::<i64>(1000, 0.03, 42))
    }

    let mut group = c.benchmark_group("serialization");
    group.bench_function("to_node_link_json (n=1000 DAG)", |b| {
        b.iter(|| dag1000().to_node_link_json())
    });
    group.bench_function("to_graphml (n=1000 DAG)", |b| {
        b.iter(|| dag1000().to_graphml())
    });
    group.bench_function("to_dot (n=1000 DAG)", |b| b.iter(|| dag1000().to_dot()));

    #[cfg(feature = "node-link-json")]
    {
        let json = dag1000().to_node_link_json();
        group.bench_function("from_node_link_json (n=1000 DAG)", |b| {
            b.iter(|| {
                let _: Dag1000 =
                    Graph::from_node_link_json(&json, |id, label| Node::new(id, label))
                        .expect("valid round-trip input");
            })
        });
    }
    #[cfg(feature = "graphml")]
    {
        let xml = dag1000().to_graphml();
        group.bench_function("from_graphml (n=1000 DAG)", |b| {
            b.iter(|| {
                let _: Dag1000 =
                    Graph::from_graphml(&xml, |ix, original, _label| Node::new(ix, original))
                        .expect("valid round-trip input");
            })
        });
    }
    group.finish();
}
