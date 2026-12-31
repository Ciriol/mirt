//! Hot paths non benchés historiquement (port 2026-12-31 de l'ancien lot
//! `wl-bench-series`, adapté à l'API adjacence A2 et au layout modulaire) :
//! `topological_order`, `descendant_ids`/`ancestor_ids`, centralités
//! (betweenness/closeness/harmonic), `modularity`/`louvain_communities`,
//! entropies de degré, `random_walk_entropy_rate`, `dijkstra`/`astar`/
//! `dag_longest_path` sur graphe pondéré et `natural_cmp` (tri de 10 000
//! chaînes). Graphes en cache partagé (`crate::common`).

use criterion::Criterion;

use crate::common::{cached_dag, cached_mt, cached_weighted_dag500};

/// Hot paths : 19 benchs (topo ×2, descendant/ancestor ×2, centralités ×6,
/// louvain/modularity ×2, entropies ×2, random walk ×1, shortest paths ×3,
/// natural_cmp ×1).
pub fn bench_hot_paths(c: &mut Criterion) {
    // topological_order : n=1000 multitree graine 7, n=5000 DAG graine 7
    // (la génération multitree est O(n²) validée : rester petit côté
    // multitree ; un DAG n=5000 ne coûte que ~0.1 s de setup).
    let g1000 = cached_mt(1000, 0.02, 7);
    c.bench_function("topological_order (n=1000 multitree)", |b| {
        b.iter(|| g1000.topological_order())
    });
    let g5000 = cached_dag(5000, 0.02, 7);
    c.bench_function("topological_order (n=5000 dag)", |b| {
        b.iter(|| g5000.topological_order())
    });

    // descendant_ids / ancestor_ids depuis un nœud d'id médian.
    let ids = g1000.all_ids();
    let mid = ids[ids.len() / 2];
    c.bench_function("descendant_ids (n=1000)", |b| {
        b.iter(|| g1000.descendant_ids(mid))
    });
    c.bench_function("ancestor_ids (n=1000)", |b| {
        b.iter(|| g1000.ancestor_ids(mid))
    });

    // Centralités sur multitree p=0.02 graine 7, n=200 et n=500.
    for &n in &[200usize, 500] {
        let g = cached_mt(n, 0.02, 7);
        c.bench_function(&format!("betweenness_centrality (n={n})"), |b| {
            b.iter(|| g.betweenness_centrality())
        });
        c.bench_function(&format!("closeness_centrality (n={n})"), |b| {
            b.iter(|| g.closeness_centrality())
        });
        c.bench_function(&format!("harmonic_centrality (n={n})"), |b| {
            b.iter(|| g.harmonic_centrality())
        });
    }

    // Modularity + Louvain sur n=100 graine 1 (Louvain coûteux : rester petit).
    // La partition Louvain est calculée une fois, hors du chronomètre.
    let gc = cached_mt(100, 0.1, 1);
    let partition = gc.louvain_communities(1);
    c.bench_function("louvain_communities (n=100 seed=1)", |b| {
        b.iter(|| gc.louvain_communities(1))
    });
    c.bench_function("modularity (n=100 seed=1, louvain partition)", |b| {
        b.iter(|| {
            gc.modularity(&partition)
                .expect("louvain partition covers all nodes")
        })
    });

    // Entropies de degré sur multitree n=1000 p=0.02 graine 7.
    c.bench_function("in_degree_entropy (n=1000)", |b| {
        b.iter(|| g1000.in_degree_entropy())
    });
    c.bench_function("out_degree_entropy (n=1000)", |b| {
        b.iter(|| g1000.out_degree_entropy())
    });

    // Marche aléatoire : matrice dense O(n²), donc n=100, iterations=200.
    let gw = cached_mt(100, 0.1, 7);
    c.bench_function("random_walk_entropy_rate (n=100, iterations=200)", |b| {
        b.iter(|| gw.random_walk_entropy_rate(200))
    });

    // dijkstra / astar / dag_longest_path sur DAG pondéré n=500 (poids
    // stockés via link_weighted), départ = premier id, goal = dernier id.
    let w = cached_weighted_dag500();
    let wids = w.all_ids();
    let (start, goal) = (wids[0], wids[wids.len() - 1]);
    c.bench_function("dijkstra (n=500 weighted DAG)", |b| {
        b.iter(|| {
            w.dijkstra(start, Some(goal), |a, b| {
                w.edge_weight(a, b).copied().unwrap_or(f64::INFINITY)
            })
        })
    });
    // Heuristique nulle : isole le coût de la boucle best-first (cf. bench_algos).
    c.bench_function("astar (n=500 weighted DAG, zero h)", |b| {
        b.iter(|| {
            w.astar(
                start,
                goal,
                |a, b| w.edge_weight(a, b).copied().unwrap_or(f64::INFINITY),
                |_| 0.0,
            )
        })
    });
    c.bench_function("dag_longest_path (n=500 weighted DAG)", |b| {
        b.iter(|| {
            w.dag_longest_path(Some(start), |a, b| {
                w.edge_weight(a, b).copied().unwrap_or(f64::INFINITY)
            })
        })
    });

    // natural_cmp (public via mirt_core::sort) : tri naturel d'un vecteur de
    // 10 000 chaînes pseudo-aléatoires mais déterministes.
    let v: Vec<String> = (0..10_000usize)
        .map(|i| format!("task-{}", (i * 7919 + 13) % 10_000))
        .collect();
    c.bench_function("natural_cmp sort (n=10000 strings)", |b| {
        b.iter(|| {
            let mut s = v.clone();
            s.sort_by(|a, b| mirt_core::sort::natural_cmp(a, b));
            s
        })
    });
}
