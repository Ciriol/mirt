//! Benchmarks Criterion pour les algorithmes clés de mirt-core.
//! Lancer : `cargo bench`
#![allow(missing_docs)] // criterion_main! génère un main sans doc

use criterion::{Criterion, criterion_group, criterion_main};
use mirt_core::Node;
use mirt_core::random::{random_dag, random_multitree};

fn bench_link_validation(c: &mut Criterion) {
    let mut g = random_multitree(500, 0.05, 42);
    for i in 501..=600 {
        g.add_node(Node::new(i, format!("extra{i}")));
    }
    c.bench_function("validate_new_link (n=600, p=0.05)", |b| {
        b.iter(|| g.validate_new_link(1, 600))
    });
}

fn bench_queries(c: &mut Criterion) {
    let g = random_multitree::<i64>(1000, 0.02, 7);
    let ids = g.all_ids();
    let x = ids[10];
    let y = ids[900];
    c.bench_function("paths_between (n=1000)", |b| {
        b.iter(|| g.paths_between(x, y))
    });
    c.bench_function("lowest_common_ancestor (n=1000)", |b| {
        b.iter(|| g.lowest_common_ancestor(x, y))
    });
    c.bench_function("lowest_common_ancestors (n=1000)", |b| {
        b.iter(|| g.lowest_common_ancestors(x, y))
    });
    c.bench_function("is_ancestor (n=1000)", |b| b.iter(|| g.is_ancestor(x, y)));
    c.bench_function("depth (n=1000)", |b| b.iter(|| g.depth(x)));
}

fn bench_structure(c: &mut Criterion) {
    let g = random_multitree::<i64>(1000, 0.02, 7);
    c.bench_function("canonical_hash (n=1000)", |b| b.iter(|| g.canonical_hash()));
    c.bench_function("canonical_hash_fast (n=1000)", |b| {
        b.iter(|| g.canonical_hash_fast())
    });
    c.bench_function("dfs_sequence_hash (n=1000)", |b| {
        b.iter(|| g.dfs_sequence_hash())
    });
    c.bench_function("transitive_reduction (n=1000)", |b| {
        b.iter(|| g.transitive_reduction())
    });
    c.bench_function("check_invariants (n=1000)", |b| {
        b.iter(|| g.check_invariants())
    });
    c.bench_function("clone graph (n=1000)", |b| b.iter(|| g.clone()));
    let small = random_multitree(100, 0.05, 7);
    // second graph on a disjoint id range (chain), so melding stays diamond-free
    let mut small2 = mirt_core::model::Graph::new();
    for i in 1001..=1100 {
        small2.add_node(Node::new(i, format!("c{i}")));
        if i > 1001 {
            small2.link(i - 1, i).expect("chain link ok");
        }
    }
    c.bench_function("meld (n=100 + n=100)", |b| {
        b.iter(|| {
            let mut c = small.clone();
            c.meld(&small2).expect("meld ok");
            c
        })
    });
}

fn bench_generators(c: &mut Criterion) {
    c.bench_function("random_multitree (n=1000, p=0.02)", |b| {
        b.iter(|| random_multitree::<i64>(1000, 0.02, 42))
    });
    c.bench_function("random_dag (n=1000, p=0.05)", |b| {
        b.iter(|| random_dag::<i64>(1000, 0.05, 42))
    });
}

fn bench_new_ops(c: &mut Criterion) {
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
                for &c in &src.get(id).expect("node exists").children {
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

criterion_group!(
    benches,
    bench_link_validation,
    bench_queries,
    bench_structure,
    bench_generators,
    bench_new_ops,
    bench_v09_v010,
    bench_closure_baseline
);
criterion_main!(benches);

/// Benchmarks for functions added in v0.9.0 and v0.10.0:
/// topological_generations, to_dot, lexicographical_topological_sort,
/// edge_weight_mut, to_graphml, to_node_link_json.
fn bench_v09_v010(c: &mut Criterion) {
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
                for &child in &src.get(id).expect("node exists").children {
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
                    g.get(id)
                        .map(|n| n.children.iter().map(move |&c| (id, c)).collect::<Vec<_>>())
                        .unwrap_or_default()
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

/// Phase 0 baseline (2026-12-21, builder/validation plan): cost of the
/// closure policy — link-by-link build as compiled (checked by default,
/// validation skipped with the `unchecked` feature), full `rebuild_closure()`,
/// and queries on a dormant vs fresh closure.
/// Run: `cargo bench -- closure` and
/// `cargo bench --features unchecked -- closure`.
fn bench_closure_baseline(c: &mut Criterion) {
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
            g.rebuild_closure();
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
    c.bench_function("closure: rebuild_closure (n=1000 DAG)", |b| {
        b.iter_batched(
            || dag1000_dormant().clone(),
            |mut g| g.rebuild_closure(),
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
