//! Phase 0 baseline (2026-12-21, builder/validation plan): cost of the
//!
//! Extrait de benches/bench.rs (refactor 2026-12-31) — noms de benchs inchangés.

use criterion::Criterion;
use mirt_core::Node;
use mirt_core::random::random_dag;

/// Phase 0 baseline (2026-12-21, builder/validation plan): cost of the
/// closure policy — link-by-link build as compiled (checked by default,
/// validation skipped with the `unchecked` feature), full `try_rebuild_closure()`,
/// and queries on a dormant vs fresh closure.
/// Run: `cargo bench -- closure` and
/// `cargo bench --features unchecked -- closure`.
pub fn bench_closure_baseline(c: &mut Criterion) {
    use criterion::BatchSize;
    use std::sync::OnceLock;

    type Dag1000 = mirt_core::model::Graph<mirt_core::Dag, Node, (), i64>;

    /// Random DAG n=1000 built once through the public API; its closure stays
    /// dormant (links from `Graph::new()` never activate the incremental path).
    fn dag1000_dormant() -> &'static Dag1000 {
        static G: OnceLock<Dag1000> = OnceLock::new();
        G.get_or_init(|| random_dag::<i64>(1000, 0.03, 42))
    }

    /// Same DAG with an explicitly rebuilt (fresh) closure.
    fn dag1000_fresh() -> &'static Dag1000 {
        static G: OnceLock<Dag1000> = OnceLock::new();
        G.get_or_init(|| {
            let mut g = dag1000_dormant().clone();
            g.try_rebuild_closure().expect("valid DAG in bench");
            g
        })
    }

    // 1. Link-by-link build, validation cost as compiled (checked by
    //    default, skipped with `unchecked`). Chain + skip links so the
    //    per-link reachability check is non-trivial.
    c.bench_function("closure: build link-by-link (n=1000 DAG)", |b| {
        b.iter(|| {
            let mut g: mirt_core::model::Graph<mirt_core::Dag> = mirt_core::model::Graph::new();
            for id in 0..1000i64 {
                g.add_node(Node::new(id, format!("n{id}")));
            }
            for id in 0..999i64 {
                g.link(id, id + 1).expect("chain link ok");
                if id % 2 == 0 && id + 2 < 1000 {
                    g.link(id, id + 2).expect("skip link ok");
                }
            }
            g
        })
    });

    // 1bis. Same build in REVERSE link order: when link (id, id+1) is
    // validated, the whole forward subgraph of id+1 already exists, so the
    // cycle-check BFS is deep. Shows how strongly the checked build cost
    // depends on link order (the future builder must pick its order
    // knowingly).
    c.bench_function(
        "closure: build link-by-link, reverse order (n=1000 DAG)",
        |b| {
            b.iter(|| {
                let mut g: mirt_core::model::Graph<mirt_core::Dag> = mirt_core::model::Graph::new();
                for id in 0..1000i64 {
                    g.add_node(Node::new(id, format!("n{id}")));
                }
                for id in (0..999i64).rev() {
                    g.link(id, id + 1).expect("chain link ok");
                    if id % 2 == 0 && id + 2 < 1000 {
                        g.link(id, id + 2).expect("skip link ok");
                    }
                }
                g
            })
        },
    );

    // 2. Full closure rebuild on the random DAG (setup clone untimed).
    c.bench_function("closure: try_rebuild_closure (n=1000 DAG)", |b| {
        b.iter_batched(
            || dag1000_dormant().clone(),
            |mut g| g.try_rebuild_closure().expect("valid DAG in bench"),
            BatchSize::SmallInput,
        )
    });

    // 3./4. The closure's only consumer is link validation
    // (`Constraints::check_link` via `reaches()`); public queries such as
    // `is_ancestor` always use on-the-fly BFS (`reachable()`), so they are
    // benched too to lock in that they do NOT benefit from a fresh closure.
    // Edges only go from lower to higher ids, so the tentative link y -> x
    // makes the cycle check ask whether x reaches y (deep forward BFS when
    // dormant, O(1) map lookup when fresh).
    let ids = dag1000_dormant().all_ids();
    let (x, y) = (ids[10], ids[900]);
    c.bench_function(
        "closure: validate_new_link, dormant closure (n=1000 DAG)",
        |b| b.iter(|| dag1000_dormant().validate_new_link(y, x)),
    );
    c.bench_function(
        "closure: validate_new_link, fresh closure (n=1000 DAG)",
        |b| b.iter(|| dag1000_fresh().validate_new_link(y, x)),
    );
    c.bench_function("closure: is_ancestor, dormant closure (n=1000 DAG)", |b| {
        b.iter(|| dag1000_dormant().is_ancestor(x, y))
    });
    c.bench_function("closure: is_ancestor, fresh closure (n=1000 DAG)", |b| {
        b.iter(|| dag1000_fresh().is_ancestor(x, y))
    });
}
