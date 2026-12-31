//! Chantier A3-3 (note 126, arbitrage #3) : coût du workflow « édition du
//!
//! Extrait de benches/bench.rs (refactor 2026-12-31) — noms de benchs inchangés.

use criterion::Criterion;
use mirt_core::Node;
use mirt_core::random::random_multitree;

/// Chantier A3-3 (note 126, arbitrage #3) : coût du workflow « édition du
/// payload + validation d'un lien » selon l'API d'édition utilisée.
///
/// `get_mut` invalide la closure incrémentale (conservative) : la
/// `validate_new_link` qui suit retombe sur le chemin **dormant** (BFS
/// on-the-fly, O(V+E) pour le cycle, une traversée par ancêtre pour le
/// diamant). `update_payload` applique la mutation à un candidat produit par
/// le callback `deep_clone` puis validé, et **préserve** la closure : la même
/// validation utilise les lookups O(1) des
/// maps `desc`/`anc`. Ce bench mesure le chemin rapide `Multitree` intégré sur
/// closure fraîche ; les closures périmées et contraintes externes conservent
/// `validate_global` complet et ne sont pas représentées ici.
///
/// Comparaison **intra-run** sur deux graphes identiques (même seed, closure
/// reconstruite à neuf dans les deux cas) : pas de biais inter-sessions.
#[allow(deprecated)] // le bras « get_mut » mesure précisément l'API dépréciée
pub fn bench_payload_update(c: &mut Criterion) {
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
                    .update_payload(id, Clone::clone, |node| node.name = format!("n{id}"))
                    .expect("node exists");
                std::hint::black_box(g_update.validate_new_link(origin, dest))
            })
        },
    );
    group.finish();
}
