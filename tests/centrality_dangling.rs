//! Centralités sur graphes incohérents : les ids pendants doivent être
//! **ignorés**, comme l'affirment les documentations de `src/centrality.rs`
//! (« dangling parent ids are skipped », « dangling children are skipped »).
//!
//! Finding (revue 2026-12-29, préexistant à P6) : `bfs_distances`
//! (src/traversal.rs) conserve les ids pendants dans sa map de distances —
//! contrat documenté et épinglé de ce helper partagé
//! (`bfs_helpers_dangling_ids_included_but_not_expanded`, src/model.rs) —
//! mais `ancestor_distances` le réutilisait sans filtrer, et
//! `accumulate_from` (Brandes) laissait les enfants pendants entrer dans
//! dist/sigma/preds. Conséquence pré-fix, mesurée par sonde :
//! - 1→2 + parent fictif 99 sur 2 : `harmonic_centrality(2) = 2.0` au lieu
//!   de 1.0, `closeness_centrality(2) = 2.0` au lieu de 1.0 (au-delà de la
//!   borne Wasserman–Faust) ;
//! - 1→2→3 + enfant fictif 99 sur 2 : `betweenness_centrality(2) = 2.0` au
//!   lieu de 1.0 (le pendant compté comme cible fantôme).
//!
//! Écrits d'abord contre le code non corrigé (protocole phase-0) : les tests
//! de rejet ci-dessous ÉCHOUAIENT pré-fix avec exactement ces valeurs.
//! `degree_centrality*` filtrait déjà les pendants (`self.get(p).is_some()`)
//! — contrôles de cohérence inclus.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::constraints::Dag;
use mirt_core::model::{Graph, Node, NodeData};
use mirt_core::random::random_dag;

/// 1→2 avec un parent fictif 99 ajouté à 2 (bypass public documenté :
/// `get_mut` + `NodeData::add_parent`).
fn graph_with_dangling_parent() -> Graph<Dag, Node, (), i64> {
    let mut g: Graph<Dag, Node, (), i64> = Graph::new();
    for id in [1, 2] {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.get_mut(2).unwrap().add_parent(99);
    g
}

/// 1→2→3 avec un enfant fictif 99 ajouté à 2.
fn graph_with_dangling_child() -> Graph<Dag, Node, (), i64> {
    let mut g: Graph<Dag, Node, (), i64> = Graph::new();
    for id in [1, 2, 3] {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.link(2, 3).unwrap();
    g.get_mut(2).unwrap().add_child(99);
    g
}

#[test]
fn harmonic_ignores_dangling_parents() {
    let g = graph_with_dangling_parent();
    let h = g.harmonic_centrality();
    // Seul le vrai parent 1 compte : 1/1 = 1.0. Pré-fix : 2.0 (99 compté).
    assert!(
        (h[&2] - 1.0).abs() < 1e-12,
        "harmonic(2) = {} au lieu de 1.0 (parent pendant 99 compté)",
        h[&2]
    );
    assert_eq!(h[&1], 0.0);
    // 99 n'est pas un nœud : absent des résultats.
    assert!(!h.contains_key(&99));
}

#[test]
fn closeness_ignores_dangling_parents() {
    let g = graph_with_dangling_parent();
    let c = g.closeness_centrality();
    // r = 2 (1 et 2 atteignent 2), s = 1, n = 2 : (1/1)·(1/1) = 1.0.
    // Pré-fix : r = 3, s = 2 → 2.0 (au-delà de la borne Wasserman–Faust).
    assert!(
        (c[&2] - 1.0).abs() < 1e-12,
        "closeness(2) = {} au lieu de 1.0 (parent pendant 99 compté)",
        c[&2]
    );
    assert_eq!(c[&1], 0.0);
    assert!(!c.contains_key(&99));
}

#[test]
fn betweenness_ignores_dangling_children() {
    let g = graph_with_dangling_child();
    let bc = g.betweenness_centrality();
    // Seule la paire (1,3) passe par 2 : 1.0. Pré-fix : 2.0 (l'enfant
    // pendant 99 compté comme cible fantôme dans l'accumulation Brandes).
    assert!(
        (bc[&2] - 1.0).abs() < 1e-12,
        "betweenness(2) = {} au lieu de 1.0 (enfant pendant 99 compté)",
        bc[&2]
    );
    assert_eq!(bc[&1], 0.0);
    assert_eq!(bc[&3], 0.0);
    assert!(!bc.contains_key(&99));
}

#[test]
fn betweenness_normalized_ignores_dangling_children() {
    let g = graph_with_dangling_child();
    let bcn = g.betweenness_centrality_normalized();
    // n = 3 nœuds réels, norm = (n-1)(n-2) = 2 : 1.0/2 = 0.5.
    // Pré-fix : 2.0/2 = 1.0.
    assert!(
        (bcn[&2] - 0.5).abs() < 1e-12,
        "betweenness_normalized(2) = {} au lieu de 0.5",
        bcn[&2]
    );
}

/// Contrôle : `degree_centrality*` filtrait déjà les ids pendants
/// (`self.get(p).is_some()`) — le comportement documenté y est tenu, pré
/// et post-fix.
#[test]
fn degree_centralities_already_ignore_dangling() {
    let g = graph_with_dangling_parent();
    let din = g.in_degree_centrality();
    let dout = g.out_degree_centrality();
    let d = g.degree_centrality();
    // n = 2, norm = 1 : in(2) = 1 (seul le parent 1), out(1) = 1.
    assert!((din[&2] - 1.0).abs() < 1e-12, "in_degree(2) = {}", din[&2]);
    assert!(
        (dout[&1] - 1.0).abs() < 1e-12,
        "out_degree(1) = {}",
        dout[&1]
    );
    assert!((d[&2] - 1.0).abs() < 1e-12, "degree(2) = {}", d[&2]);
    assert_eq!(din[&1], 0.0);
    assert_eq!(dout[&2], 0.0);
}

/// Oracle invariant (le plus fort) : **ajouter des ids pendants ne doit
/// changer aucune centralité** — sur des DAGs aléatoires cohérents, on
/// injecte un parent pendant et un enfant pendant sur chaque nœud, puis on
/// compare toutes les mesures avant/après. Pré-fix : harmonic, closeness et
/// betweenness divergent ; post-fix : toutes identiques.
#[test]
fn dangling_ids_do_not_change_any_centrality_on_random_dags() {
    for seed in 1..=5u64 {
        let mut g = random_dag::<i64>(6, 0.3, seed);
        let before_h = g.harmonic_centrality();
        let before_c = g.closeness_centrality();
        let before_b = g.betweenness_centrality();
        let before_bn = g.betweenness_centrality_normalized();
        let before_d = g.degree_centrality();
        let before_din = g.in_degree_centrality();
        let before_dout = g.out_degree_centrality();

        // Injection d'ids pendants hors de l'espace des ids réels (1..=6).
        for id in g.all_ids() {
            g.get_mut(id).unwrap().add_parent(9001);
            g.get_mut(id).unwrap().add_child(9002);
        }

        let after_h = g.harmonic_centrality();
        let after_c = g.closeness_centrality();
        let after_b = g.betweenness_centrality();
        let after_bn = g.betweenness_centrality_normalized();
        let after_d = g.degree_centrality();
        let after_din = g.in_degree_centrality();
        let after_dout = g.out_degree_centrality();

        for (&id, &v) in &before_h {
            assert!(
                (after_h[&id] - v).abs() < 1e-12,
                "seed {seed} nœud {id} : harmonic {} → {} (le pendant a changé la mesure)",
                v,
                after_h[&id]
            );
        }
        for (&id, &v) in &before_c {
            assert!(
                (after_c[&id] - v).abs() < 1e-12,
                "seed {seed} nœud {id} : closeness {} → {}",
                v,
                after_c[&id]
            );
        }
        for (&id, &v) in &before_b {
            assert!(
                (after_b[&id] - v).abs() < 1e-12,
                "seed {seed} nœud {id} : betweenness {} → {}",
                v,
                after_b[&id]
            );
        }
        for (&id, &v) in &before_bn {
            assert!(
                (after_bn[&id] - v).abs() < 1e-12,
                "seed {seed} nœud {id} : betweenness_normalized {} → {}",
                v,
                after_bn[&id]
            );
        }
        for (&id, &v) in &before_d {
            assert!(
                (after_d[&id] - v).abs() < 1e-12,
                "seed {seed} nœud {id} : degree {} → {}",
                v,
                after_d[&id]
            );
        }
        for (&id, &v) in &before_din {
            assert!(
                (after_din[&id] - v).abs() < 1e-12,
                "seed {seed} nœud {id} : in_degree {} → {}",
                v,
                after_din[&id]
            );
        }
        for (&id, &v) in &before_dout {
            assert!(
                (after_dout[&id] - v).abs() < 1e-12,
                "seed {seed} nœud {id} : out_degree {} → {}",
                v,
                after_dout[&id]
            );
        }
    }
}
