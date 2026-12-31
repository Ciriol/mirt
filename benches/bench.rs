//! Benchmarks Criterion pour les algorithmes clés de mirt-core.
//! Lancer : `cargo bench`
#![allow(missing_docs)] // criterion_main! génère un main sans doc
#![allow(clippy::expect_used)] // dev code (benches/examples): expect allowed — F7, MR-4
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

/// Centrality benchmarks (lot P5): `harmonic_centrality` on a random
/// multitree n=1000, fixed seed — hot path probed for the bit-determinism
/// fix (sum order). Run:
/// `cargo bench --bench bench -- harmonic_centrality --save-baseline <name>`
/// then compare with `--baseline <name>`.
fn bench_centrality(c: &mut Criterion) {
    use std::sync::OnceLock;

    fn mt1000() -> &'static mirt_core::model::Graph<mirt_core::Multitree, Node, (), i64> {
        static G: OnceLock<mirt_core::model::Graph<mirt_core::Multitree, Node, (), i64>> =
            OnceLock::new();
        G.get_or_init(|| random_multitree::<i64>(1000, 0.02, 7))
    }

    c.bench_function("harmonic_centrality (n=1000 multitree)", |b| {
        b.iter(|| mt1000().harmonic_centrality())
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

/// Lot 20 P2 — groupe `algos` : dijkstra / astar / dag_longest_path sur graphe
/// aléatoire n=1000 (seed fixe), pour mesurer l'impact du fix `key()`
/// monotone sur tout f64 (astar) et du filtre `is_finite` (famille
/// `dag_longest_path*`). Lancer :
/// `cargo bench --bench bench -- algos`.
fn bench_algos(c: &mut Criterion) {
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

/// Batch perfs sérialisation : writers `to_node_link_json` / `to_graphml` /
/// `to_dot` et readers `from_node_link_json` / `from_graphml` (round-trip).
/// Lancer : `cargo bench --features node-link-json,graphml -- serialization`.
fn bench_serialization(c: &mut Criterion) {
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

/// Chantier A3-3 (note 126, arbitrage #3) : coût du workflow « édition du
/// payload + validation d'un lien » selon l'API d'édition utilisée.
///
/// `get_mut` invalide la closure incrémentale (conservative) : la
/// `validate_new_link` qui suit retombe sur le chemin **dormant** (BFS
/// on-the-fly, O(V+E) pour le cycle, une traversée par ancêtre pour le
/// diamant). `update_payload` applique la mutation à un candidat validé puis
/// **préserve** la closure : la même validation utilise les lookups O(1) des
/// maps `desc`/`anc`. Ce bench mesure le chemin rapide `Multitree` intégré sur
/// closure fraîche ; les closures périmées et contraintes externes conservent
/// `validate_global` complet et ne sont pas représentées ici.
///
/// Comparaison **intra-run** sur deux graphes identiques (même seed, closure
/// reconstruite à neuf dans les deux cas) : pas de biais inter-sessions.
#[allow(deprecated)] // le bras « get_mut » mesure précisément l'API dépréciée
fn bench_payload_update(c: &mut Criterion) {
    let build = || {
        // Même graphe que bench_link_validation (n=600) pour comparabilité
        // avec les chiffres documentés (docs/benchmarks.md).
        let mut g = random_multitree::<i64>(500, 0.05, 42);
        for i in 501i64..=600 {
            g.add_node(Node::new(i, format!("extra{i}")));
        }
        g.try_rebuild_closure()
            .expect("closure rebuild on a valid graph");
        g
    };
    // Paire (origin, dest) valide et déterministe : première paire candidate
    // acceptée par validate_new_link sur le graphe à closure fraîche (mêmes
    // sémantiques sur les deux graphes, seule la performance diffère).
    // Origine puisée au milieu du graphe (ancêtres non triviaux → le check
    // diamant dormant paie une traversée par ancêtre).
    let probe = build();
    let ids = probe.all_ids();
    let n = ids.len();
    let mut pair = None;
    'probe: for &o in ids.iter().skip(n / 4).take(40) {
        for &d in ids.iter().skip(3 * n / 4).take(40) {
            if probe.validate_new_link(o, d).is_ok() {
                pair = Some((o, d));
                break 'probe;
            }
        }
    }
    let (origin, dest) = pair.expect("a valid prospective link exists on this seed");

    let mut g_get_mut = build();
    let mut g_update = build();
    let mut group = c.benchmark_group("payload_update");
    group.bench_function(
        "get_mut edit + validate_new_link (closure invalidated)",
        |b| {
            let mut i = 0usize;
            b.iter(|| {
                let id = ids[i % n];
                i += 1;
                g_get_mut.get_mut(id).expect("node exists").name = format!("n{id}");
                std::hint::black_box(g_get_mut.validate_new_link(origin, dest))
            })
        },
    );
    group.bench_function(
        "update_payload edit + validate_new_link (closure preserved)",
        |b| {
            let mut i = 0usize;
            b.iter(|| {
                let id = ids[i % n];
                i += 1;
                g_update
                    .update_payload(id, |node| node.name = format!("n{id}"))
                    .expect("node exists");
                std::hint::black_box(g_update.validate_new_link(origin, dest))
            })
        },
    );
    group.finish();
}

criterion_group!(
    benches,
    bench_link_validation,
    bench_queries,
    bench_structure,
    bench_generators,
    bench_centrality,
    bench_new_ops,
    bench_algos,
    bench_v09_v010,
    bench_serialization,
    bench_closure_baseline,
    bench_builder,
    bench_transaction,
    bench_payload_update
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

/// Phase 0 baseline (2026-12-21, builder/validation plan): cost of the
/// closure policy — link-by-link build as compiled (checked by default,
/// validation skipped with the `unchecked` feature), full `try_rebuild_closure()`,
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

/// Phase 2: GraphBuilder vs link-by-link construction (plan benchmarks).
/// Same source data through every path. Run:
/// `cargo bench -- builder` and `cargo bench --features unchecked -- builder`
/// (under `unchecked`, the link-by-link path skips validation while the
/// builder still validates at build() — the comparison of interest).
fn bench_builder(c: &mut Criterion) {
    use mirt_core::Dag;
    use mirt_core::builder::GraphBuilder;
    use std::sync::OnceLock;

    struct Source {
        nodes: Vec<i64>,
        edges: Vec<(i64, i64)>,
        weighted_edges: Vec<(i64, i64, f64)>,
    }

    /// Random DAG n=1000 p=0.03, extracted once into plain vectors
    /// (edges in ascending (origin, dest) order = forward build order).
    fn source() -> &'static Source {
        static S: OnceLock<Source> = OnceLock::new();
        S.get_or_init(|| {
            let g = random_dag::<i64>(1000, 0.03, 42);
            let nodes = g.all_ids();
            let mut edges = Vec::new();
            let mut weighted_edges = Vec::new();
            let mut w = 0.0f64;
            for &id in &nodes {
                for &child in g.children(id) {
                    edges.push((id, child));
                    w = (w * 1.1 + 0.7) % 9.0 - 4.0;
                    weighted_edges.push((id, child, w));
                }
            }
            Source {
                nodes,
                edges,
                weighted_edges,
            }
        })
    }

    /// Random multitree n=1000 p=0.02, same extraction. Only used by the
    /// multitree builder bench, which is gated on `not(unchecked)`.
    #[cfg(not(feature = "unchecked"))]
    fn mt_source() -> &'static Source {
        static S: OnceLock<Source> = OnceLock::new();
        S.get_or_init(|| {
            let g = random_multitree::<i64>(1000, 0.02, 7);
            let nodes = g.all_ids();
            let mut edges = Vec::new();
            for &id in &nodes {
                for &child in g.children(id) {
                    edges.push((id, child));
                }
            }
            Source {
                nodes,
                edges,
                weighted_edges: Vec::new(),
            }
        })
    }

    fn chain_source(n: i64) -> (Vec<i64>, Vec<(i64, i64)>) {
        let nodes: Vec<i64> = (1..=n).collect();
        let edges: Vec<(i64, i64)> = (1..n).map(|i| (i, i + 1)).collect();
        (nodes, edges)
    }

    fn star_source(n: i64) -> (Vec<i64>, Vec<(i64, i64)>) {
        let nodes: Vec<i64> = (0..n).collect();
        let edges: Vec<(i64, i64)> = (1..n).map(|i| (0, i)).collect();
        (nodes, edges)
    }

    // 1. Current default path: link-by-link checked from the same data.
    c.bench_function("builder: link-by-link checked (n=1000 DAG)", |b| {
        b.iter(|| {
            let mut g: mirt_core::model::Graph<Dag> = mirt_core::model::Graph::new();
            for &id in &source().nodes {
                g.add_node(Node::new(id, format!("n{id}")));
            }
            for &(o, d) in &source().edges {
                g.link(o, d).expect("forward link ok");
            }
            g
        })
    });

    // 1bis. Same path in REVERSE edge order: per-link validation BFS becomes
    // deep (phase-0 finding: checked build cost is order-dependent). This is
    // the case where deferred whole-graph validation should win.
    c.bench_function(
        "builder: link-by-link checked, reverse order (n=1000 DAG)",
        |b| {
            b.iter(|| {
                let mut g: mirt_core::model::Graph<Dag> = mirt_core::model::Graph::new();
                for &id in &source().nodes {
                    g.add_node(Node::new(id, format!("n{id}")));
                }
                for &(o, d) in source().edges.iter().rev() {
                    g.link(o, d).expect("reverse link ok");
                }
                g
            })
        },
    );

    // 2. Builder, deferred closure (default build()).
    c.bench_function("builder: GraphBuilder::build deferred (n=1000 DAG)", |b| {
        b.iter(|| {
            let mut bb: GraphBuilder<Dag> = GraphBuilder::new();
            for &id in &source().nodes {
                bb.add_node(Node::new(id, format!("n{id}")))
                    .expect("unique id");
            }
            for &(o, d) in &source().edges {
                bb.link(o, d);
            }
            bb.build().expect("valid DAG")
        })
    });

    // 3. Builder + eager closure (opt-in rebuild at build time).
    c.bench_function(
        "builder: GraphBuilder::build_with_closure (n=1000 DAG)",
        |b| {
            b.iter(|| {
                let mut bb: GraphBuilder<Dag> = GraphBuilder::new();
                for &id in &source().nodes {
                    bb.add_node(Node::new(id, format!("n{id}")))
                        .expect("unique id");
                }
                for &(o, d) in &source().edges {
                    bb.link(o, d);
                }
                bb.build_with_closure().expect("valid DAG")
            })
        },
    );

    // 4. Builder under Multitree: measures the diamond check inside
    // validate_global on top of the structural checks. Skipped under
    // `unchecked`: the random_multitree generator itself skips link
    // validation then and can emit diamonds, which the builder rightly
    // rejects (fail-closed works — observed while benchmarking).
    #[cfg(not(feature = "unchecked"))]
    c.bench_function(
        "builder: GraphBuilder::build deferred (n=1000 multitree)",
        |b| {
            b.iter(|| {
                let mut bb: GraphBuilder<mirt_core::Multitree> = GraphBuilder::new();
                for &id in &mt_source().nodes {
                    bb.add_node(Node::new(id, format!("n{id}")))
                        .expect("unique id");
                }
                for &(o, d) in &mt_source().edges {
                    bb.link(o, d);
                }
                bb.build().expect("valid multitree")
            })
        },
    );

    // 5./6. Shape games: chain and star, builder deferred.
    c.bench_function(
        "builder: GraphBuilder::build deferred (chain n=1000)",
        |b| {
            b.iter(|| {
                let (nodes, edges) = chain_source(1000);
                let mut bb: GraphBuilder<Dag> = GraphBuilder::new();
                for &id in &nodes {
                    bb.add_node(Node::new(id, format!("n{id}")))
                        .expect("unique id");
                }
                for &(o, d) in &edges {
                    bb.link(o, d);
                }
                bb.build().expect("valid chain")
            })
        },
    );
    c.bench_function("builder: GraphBuilder::build deferred (star n=1000)", |b| {
        b.iter(|| {
            let (nodes, edges) = star_source(1000);
            let mut bb: GraphBuilder<Dag> = GraphBuilder::new();
            for &id in &nodes {
                bb.add_node(Node::new(id, format!("n{id}")))
                    .expect("unique id");
            }
            for &(o, d) in &edges {
                bb.link(o, d);
            }
            bb.build().expect("valid star")
        })
    });

    // 7. Weighted game.
    c.bench_function(
        "builder: GraphBuilder::build deferred (weighted n=1000 DAG)",
        |b| {
            b.iter(|| {
                let mut bb: GraphBuilder<Dag, Node, f64> = GraphBuilder::new();
                for &id in &source().nodes {
                    bb.add_node(Node::new(id, format!("n{id}")))
                        .expect("unique id");
                }
                for &(o, d, w) in &source().weighted_edges {
                    bb.link_weighted(o, d, w);
                }
                bb.build().expect("valid weighted DAG")
            })
        },
    );

    // 8./9. The closure's real consumer is link validation: cost of
    // validate_new_link on a builder-built graph, deferred vs eager closure.
    fn built_deferred() -> &'static mirt_core::model::Graph<Dag, Node, (), i64> {
        static G: OnceLock<mirt_core::model::Graph<Dag, Node, (), i64>> = OnceLock::new();
        G.get_or_init(|| {
            let mut bb: GraphBuilder<Dag> = GraphBuilder::new();
            for &id in &source().nodes {
                bb.add_node(Node::new(id, format!("n{id}")))
                    .expect("unique id");
            }
            for &(o, d) in &source().edges {
                bb.link(o, d);
            }
            bb.build().expect("valid DAG")
        })
    }
    fn built_eager() -> &'static mirt_core::model::Graph<Dag, Node, (), i64> {
        static G: OnceLock<mirt_core::model::Graph<Dag, Node, (), i64>> = OnceLock::new();
        G.get_or_init(|| {
            let mut bb: GraphBuilder<Dag> = GraphBuilder::new();
            for &id in &source().nodes {
                bb.add_node(Node::new(id, format!("n{id}")))
                    .expect("unique id");
            }
            for &(o, d) in &source().edges {
                bb.link(o, d);
            }
            bb.build_with_closure().expect("valid DAG")
        })
    }
    let ids = &source().nodes;
    let (x, y) = (ids[10], ids[900]);
    c.bench_function(
        "builder: validate_new_link after deferred build (n=1000 DAG)",
        |b| b.iter(|| built_deferred().validate_new_link(y, x)),
    );
    c.bench_function(
        "builder: validate_new_link after eager build (n=1000 DAG)",
        |b| b.iter(|| built_eager().validate_new_link(y, x)),
    );
}

/// Phase 3: transaction (clone-on-write MVP) overhead vs direct execution.
/// Run: `cargo bench --bench bench -- transaction`.
fn bench_transaction(c: &mut Criterion) {
    use criterion::BatchSize;
    use mirt_core::Dag;
    use std::sync::OnceLock;

    fn chain1000() -> &'static mirt_core::model::Graph<Dag, Node, (), i64> {
        static G: OnceLock<mirt_core::model::Graph<Dag, Node, (), i64>> = OnceLock::new();
        G.get_or_init(|| {
            let mut g: mirt_core::model::Graph<Dag> = mirt_core::model::Graph::new();
            for id in 1..=1000i64 {
                g.add_node(Node::new(id, format!("n{id}")));
            }
            for id in 1..1000i64 {
                g.link(id, id + 1).expect("chain link ok");
            }
            g
        })
    }

    /// Skip links (i, i+2) for odd i: absent from a pure chain, valid under
    /// Dag (forward ids, no cycle).
    fn skip_links() -> &'static Vec<(i64, i64)> {
        static L: OnceLock<Vec<(i64, i64)>> = OnceLock::new();
        L.get_or_init(|| (1..998i64).step_by(2).map(|i| (i, i + 2)).collect())
    }

    // Direct execution on a pre-existing graph (setup clone untimed).
    c.bench_function("transaction: direct 100 links (chain n=1000)", |b| {
        b.iter_batched(
            || chain1000().clone(),
            |mut g| {
                for &(o, d) in skip_links().iter().take(100) {
                    g.link(o, d).expect("skip link ok");
                }
                g
            },
            BatchSize::SmallInput,
        )
    });

    // Same ops through clone-on-write: the internal clone is the MVP cost.
    c.bench_function("transaction: tx 100 links + commit (chain n=1000)", |b| {
        b.iter_batched(
            || chain1000().clone(),
            |mut g| {
                {
                    let mut tx = g.transaction();
                    for &(o, d) in skip_links().iter().take(100) {
                        tx.link(o, d).expect("skip link ok");
                    }
                    tx.commit();
                }
                g
            },
            BatchSize::SmallInput,
        )
    });

    // Commit-only: the pure clone cost of the MVP.
    c.bench_function("transaction: commit only (clone cost, chain n=1000)", |b| {
        b.iter_batched(
            || chain1000().clone(),
            |mut g| {
                let tx = g.transaction();
                tx.commit();
                g
            },
            BatchSize::SmallInput,
        )
    });
}
