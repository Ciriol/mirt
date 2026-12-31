//! Phase 2: GraphBuilder vs link-by-link construction (plan benchmarks).
//!
//! Extrait de benches/bench.rs (refactor 2026-12-31) — noms de benchs inchangés.

use criterion::Criterion;
use mirt_core::Node;
use mirt_core::random::random_dag;
#[cfg(not(feature = "unchecked"))] // mt_source() uniquement
use mirt_core::random::random_multitree;

/// Phase 2: GraphBuilder vs link-by-link construction (plan benchmarks).
/// Same source data through every path. Run:
/// `cargo bench -- builder` and `cargo bench --features unchecked -- builder`
/// (under `unchecked`, the link-by-link path skips validation while the
/// builder still validates at build() — the comparison of interest).
pub fn bench_builder(c: &mut Criterion) {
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
