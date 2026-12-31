//! Caches partagés de graphes pour les benchs (refactor 2026-12-31) :
//! graphes à graine fixe générés **une seule fois**, hors de tout chronomètre
//! Criterion (la génération est O(n²) avec validation). Réutilisés par
//! `hash_series.rs` et `hot_paths.rs`.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use mirt_core::Node;
use mirt_core::random::{random_dag, random_multitree};

/// Graphe multitarbre typé (nœuds `Node`, arêtes non pondérées, ids i64).
pub type MtGraph = mirt_core::model::Graph<mirt_core::Multitree, Node, (), i64>;
/// Graphe DAG typé (nœuds `Node`, arêtes non pondérées, ids i64).
pub type DagGraph = mirt_core::model::Graph<mirt_core::Dag, Node, (), i64>;
/// Graphe DAG pondéré typé (poids f64).
pub type WeightedDagGraph = mirt_core::model::Graph<mirt_core::Dag, Node, f64, i64>;

type MtCache = Mutex<HashMap<(usize, u64, u64), &'static MtGraph>>;
type DagCache = Mutex<HashMap<(usize, u64, u64), &'static DagGraph>>;

/// Multitree aléatoire (n, p, seed) en cache statique : généré une seule fois,
/// hors de toute mesure Criterion.
pub fn cached_mt(n: usize, p: f64, seed: u64) -> &'static MtGraph {
    static CACHE: OnceLock<MtCache> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard
        .entry((n, p.to_bits(), seed))
        .or_insert_with(|| Box::leak(Box::new(random_multitree::<i64>(n, p, seed))))
}

/// DAG aléatoire (n, p, seed) en cache statique (voir [`cached_mt`]).
pub fn cached_dag(n: usize, p: f64, seed: u64) -> &'static DagGraph {
    static CACHE: OnceLock<DagCache> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard
        .entry((n, p.to_bits(), seed))
        .or_insert_with(|| Box::leak(Box::new(random_dag::<i64>(n, p, seed))))
}

/// DAG pondéré n=500 p=0.05 graine 7, poids déterministes dans [0, 9) posés
/// via `link_weighted` (même récurrence que `bench_algos`), construit une
/// seule fois hors du chronomètre. API adjacence A2 : `Graph::children(id)`.
pub fn cached_weighted_dag500() -> &'static WeightedDagGraph {
    static G: OnceLock<WeightedDagGraph> = OnceLock::new();
    G.get_or_init(|| {
        let src = cached_dag(500, 0.05, 7);
        let mut g: WeightedDagGraph = mirt_core::model::Graph::new();
        for id in src.all_ids() {
            g.add_node(Node::new(id, format!("n{id}")));
        }
        let mut w = 0.0f64;
        for id in src.all_ids() {
            for &c in src.children(id) {
                w = (w * 1.1 + 0.7) % 9.0;
                g.link_weighted(id, c, w).expect("forward link ok");
            }
        }
        g
    })
}
