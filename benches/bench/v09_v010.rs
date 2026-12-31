//! Benchmarks for functions added in v0.9.0 and v0.10.0:
//!
//! Extrait de benches/bench.rs (refactor 2026-12-31) — noms de benchs inchangés.

use criterion::Criterion;
use mirt_core::Node;
use mirt_core::random::random_dag;

/// Benchmarks for functions added in v0.9.0 and v0.10.0:
/// topological_generations, to_dot, lexicographical_topological_sort,
/// edge_weight_mut, to_graphml, to_node_link_json.
pub fn bench_v09_v010(c: &mut Criterion) {
    use std::sync::OnceLock;

    fn dag1000() -> &'static mirt_core::model::Graph<mirt_core::Dag, Node, (), i64> {
        static G: OnceLock<mirt_core::model::Graph<mirt_core::Dag, Node, (), i64>> =
            OnceLock::new();
        G.get_or_init(|| random_dag::<i64>(1000, 0.03, 42))
    }

    fn weighted_dag1000() -> &'static mirt_core::model::Graph<mirt_core::Dag, Node, f64, i64> {
        static G: OnceLock<mirt_core::model::Graph<mirt_core::Dag, Node, f64, i64>> =
            OnceLock::new();
        G.get_or_init(|| {
            let src = random_dag::<i64>(1000, 0.03, 42);
            let mut g: mirt_core::model::Graph<mirt_core::Dag, Node, f64, i64> =
                mirt_core::model::Graph::new();
            for id in src.all_ids() {
                g.add_node(Node::new(id, format!("n{id}")));
            }
            let mut w = 0.0f64;
            for id in src.all_ids() {
                for &child in src.children(id) {
                    w = (w * 1.1 + 0.7) % 9.0 - 4.0;
                    g.link_weighted(id, child, w).expect("forward link ok");
                }
            }
            g
        })
    }

    // --- v0.9.0: topological_generations ---
    c.bench_function("topological_generations (n=1000 DAG)", |b| {
        b.iter(|| dag1000().topological_generations())
    });

    // --- v0.9.0: to_dot ---
    c.bench_function("to_dot (n=1000 DAG)", |b| b.iter(|| dag1000().to_dot()));

    // --- v0.10.0: lexicographical_topological_sort ---
    c.bench_function("lexicographical_topological_sort by id (n=1000 DAG)", |b| {
        b.iter(|| dag1000().lexicographical_topological_sort(|n: &Node| n.id))
    });
    c.bench_function(
        "lexicographical_topological_sort by name (n=1000 DAG)",
        |b| b.iter(|| dag1000().lexicographical_topological_sort(|n: &Node| n.name.clone())),
    );

    // --- v0.10.0: edge_weight_mut ---
    c.bench_function("edge_weight_mut (n=1000 weighted DAG)", |b| {
        b.iter(|| {
            let mut g = weighted_dag1000().clone();
            // Collect edges first to avoid borrow conflicts
            let edges: Vec<(i64, i64)> = g
                .all_ids()
                .iter()
                .take(100)
                .flat_map(|&id| {
                    g.children(id)
                        .iter()
                        .map(move |&c| (id, c))
                        .collect::<Vec<_>>()
                })
                .collect();
            for (origin, dest) in edges {
                if let Some(w) = g.edge_weight_mut(origin, dest) {
                    *w += 1.0;
                }
            }
            g
        })
    });

    // --- v0.10.0: to_graphml ---
    c.bench_function("to_graphml (n=1000 DAG)", |b| {
        b.iter(|| dag1000().to_graphml())
    });

    // --- v0.10.0: to_node_link_json ---
    c.bench_function("to_node_link_json (n=1000 DAG)", |b| {
        b.iter(|| dag1000().to_node_link_json())
    });
}
