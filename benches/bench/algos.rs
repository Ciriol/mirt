//! Lot 20 P2 — groupe `algos` : dijkstra / astar / dag_longest_path sur graphe
//!
//! Extrait de benches/bench.rs (refactor 2026-12-31) — noms de benchs inchangés.

use criterion::Criterion;
use mirt_core::Node;
use mirt_core::random::{random_dag, random_multitree};

/// Lot 20 P2 — groupe `algos` : dijkstra / astar / dag_longest_path sur graphe
/// aléatoire n=1000 (seed fixe), pour mesurer l'impact du fix `key()`
/// monotone sur tout f64 (astar) et du filtre `is_finite` (famille
/// `dag_longest_path*`). Lancer :
/// `cargo bench --bench bench -- algos`.
pub fn bench_algos(c: &mut Criterion) {
    use mirt_core::constraints::Dag;
    use std::sync::OnceLock;

    type DagW = mirt_core::model::Graph<Dag, Node, f64, i64>;

    /// Random DAG n=1000 p=0.03 seed 42, poids stockés déterministes in
    /// [0, 9) (non négatifs : entrée réaliste pour dijkstra/astar).
    fn weighted_dag1000() -> &'static DagW {
        static G: OnceLock<DagW> = OnceLock::new();
        G.get_or_init(|| {
            let src = random_dag::<i64>(1000, 0.03, 42);
            let mut g: DagW = mirt_core::model::Graph::new();
            for id in src.all_ids() {
                g.add_node(Node::new(id, format!("n{id}")));
            }
            let mut w = 0.0f64;
            for id in src.all_ids() {
                for &child in src.children(id) {
                    w = (w * 1.1 + 0.7) % 9.0;
                    g.link_weighted(id, child, w).expect("forward link ok");
                }
            }
            g
        })
    }

    let g = weighted_dag1000();
    let ids = g.all_ids();
    let (start, goal) = (ids[0], ids[999]);

    let mut group = c.benchmark_group("algos");
    group.bench_function("dijkstra (n=1000 DAG, stored weights)", |b| {
        b.iter(|| {
            g.dijkstra(start, Some(goal), |a, b| {
                g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY)
            })
        })
    });
    // Zero heuristic: A* then does exactly the same work as Dijkstra, so this
    // bench isolates the cost of the heap `key()` mapping (constat P2-1).
    // A negative admissible h is correctness-pinned in tests, but pre/post
    // fix it does a different amount of work (early wrong exit pre-fix),
    // so it is not usable as a perf baseline.
    group.bench_function("astar (n=1000 DAG, zero h)", |b| {
        b.iter(|| {
            g.astar(
                start,
                goal,
                |a, b| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY),
                |_| 0.0,
            )
        })
    });
    group.bench_function("dag_longest_path global (n=1000 DAG)", |b| {
        b.iter(|| {
            g.dag_longest_path(None, |a, b| {
                g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY)
            })
        })
    });
    // Multitree n=1000 seed 7, coûts unitaires (plus long chemin = chaîne la
    // plus profonde).
    let mt = random_multitree::<i64>(1000, 0.02, 7);
    let mt_start = mt.all_ids()[0];
    group.bench_function("dag_longest_path (n=1000 multitree, unit cost)", |b| {
        b.iter(|| mt.dag_longest_path(Some(mt_start), |_, _| 1.0))
    });
    group.finish();
}
