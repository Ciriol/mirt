//! Phase-0 probes — MR-2 « panics algos fail-closed » (backlog note 119,
//! findings F3 + F4). F5 (`petgraph_compat::node_bound` sur ids négatifs)
//! fait l'objet d'un arbitrage de conception séparé : le trait petgraph
//! `NodeIndexable` n'a pas de canal d'erreur.
//!
//! Écrites contre le code NON corrigé d'abord (pattern phase-0 du projet) :
//! sur master (`92d5921`) les probes F3/F4 ÉCHOUENT (panic réel / hang
//! détecté par watchdog) ; le fix de cette même MR les rend vertes. Les
//! probes de préservation passent avant ET après.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::model::{Graph, Node, NodeData};
use mirt_core::shortest_path::ShortestPaths;
use std::collections::HashMap;
use std::panic::catch_unwind;
use std::sync::mpsc;
use std::time::Duration;

/// F3 — `in_degree_entropy` ne doit pas paniquer (underflow `usize` sur
/// `nodes().len() - indeg.len()`) quand des ids de parents **pendants**
/// (non nœuds du graphe) gonflent `indeg` au-delà du nombre de nœuds —
/// constructible via les mutators publics `NodeData::add_parent` +
/// `Graph::get_mut`. Post-fix : les parents pendants sont ignorés →
/// histogramme {0: 2} → entropie 0.0.
#[test]
fn probe_in_degree_entropy_dangling_parents_never_panics() {
    let mut g: Graph = Graph::new();
    g.add_node(Node::new(1, "a"));
    g.add_node(Node::new(2, "b"));
    {
        let n1 = g.get_mut(1).expect("nœud 1 présent");
        n1.add_parent(98);
        n1.add_parent(99);
        n1.add_parent(100); // 3 parents pendants → indeg.len()=3 > nodes().len()=2
    }
    let result = catch_unwind(std::panic::AssertUnwindSafe(|| g.in_degree_entropy()));
    match result {
        Ok(h) => {
            assert!(h.is_finite(), "PROBE F3: entropie non finie: {h}");
            assert_eq!(
                h, 0.0,
                "PROBE F3: parents pendants ignorés → 2 nœuds de degré entrant 0 → entropie 0.0, obtenu {h}"
            );
        }
        Err(_) => panic!(
            "PROBE F3: in_degree_entropy a paniqué (underflow usize) au lieu de retourner une valeur"
        ),
    }
}

/// MAJOR (revue maintainer 2026-12-29) — l'ancienne implémentation calculait
/// l'entropie des degrés **sortants** (map parent → nombre d'enfants) et non
/// entrants. Sur cette fixture asymétrique les deux diffèrent :
/// degrés entrants [0,1,1,1] → H = 0.811278 bit ; degrés sortants [2,1,0,0]
/// → H = 1.5 bit (l'ancienne valeur, verrouillée par ce probe).
///
/// Oracle indépendant : les degrés entrants sont écrits à la main depuis la
/// sémantique de la fixture (nœud 1 sans parent, nœuds 2/3/4 avec exactement
/// un parent existant), et l'entropie de Shannon est recalculée ici — la
/// valeur littérale 0.8112781244591328 est épinglée pour que l'oracle lui-même
/// soit vérifiable hors de la bibliothèque.
#[test]
fn probe_in_degree_entropy_asymmetric_oracle() {
    let mut g: Graph = Graph::new();
    for id in 1..=4 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.link(1, 3).unwrap();
    g.link(2, 4).unwrap();

    // Oracle : histogramme des degrés entrants {0: 1, 1: 3} (n = 4).
    let indegrees = [0usize, 1, 1, 1];
    let n = indegrees.len() as f64;
    let mut counts: HashMap<usize, usize> = HashMap::new();
    for d in indegrees {
        *counts.entry(d).or_insert(0) += 1;
    }
    let expected: f64 = -counts
        .values()
        .map(|&c| {
            let p = c as f64 / n;
            p * p.log2()
        })
        .sum::<f64>();
    // Épingle la valeur de l'oracle (calculée hors bibliothèque) :
    // H = 0.5 + 0.75·log2(4/3) = 0.8112781244591328.
    assert!(
        (expected - 0.8112781244591328).abs() < 1e-12,
        "oracle lui-même faux: {expected}"
    );

    let h = g.in_degree_entropy();
    assert!(
        (h - expected).abs() < 1e-12,
        "PROBE oracle: entropie entrante fausse: {h} (attendu {expected} ; l'ancien bug renvoyait 1.5)"
    );
    let hn = g.normalized_in_degree_entropy();
    assert!(
        (hn - expected / 2.0).abs() < 1e-12,
        "PROBE oracle: entropie normalisée fausse: {hn} (attendu {})",
        expected / 2.0
    );
    // L'ancienne valeur boguée (entropie sortante) ne doit plus être renvoyée.
    assert!(
        (h - 1.5).abs() > 1e-6,
        "PROBE oracle: la valeur sortante 1.5 est encore renvoyée"
    );
}

/// F4 — `path_to` ne doit jamais boucler indéfiniment : `dist`/`pred` sont des
/// champs **publics**, une map `pred` cyclique est constructible → la marche
/// doit être bornée et retourner `None` (fail-closed). Watchdog 5 s : pre-fix
/// la boucle infinie fait échouer la probe par timeout.
#[test]
fn probe_path_to_cyclic_pred_terminates() {
    let mut sp: ShortestPaths<i64> = ShortestPaths {
        dist: HashMap::new(),
        pred: HashMap::new(),
    };
    sp.dist.insert(1, 0.0);
    sp.dist.insert(2, 1.0);
    sp.pred.insert(1, 2);
    sp.pred.insert(2, 1); // cycle 1 <-> 2, start=0 hors du cycle
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let r = catch_unwind(move || sp.path_to(0, 1));
        let _ = tx.send(r);
    });
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(None)) => {} // post-fix : cycle → None (fail-closed)
        Ok(Ok(Some(path))) => {
            panic!("PROBE F4: pred cyclique devrait retourner None, obtenu Some({path:?})")
        }
        Ok(Err(_)) => panic!("PROBE F4: path_to a paniqué sur pred cyclique"),
        Err(_) => panic!(
            "PROBE F4: HANG détecté — path_to n'a pas terminé en 5 s sur pred cyclique (boucle infinie)"
        ),
    }
}

/// Préservation F4 — chaîne `pred` valide : chemin reconstruit correct,
/// target == start, cible inatteignable.
#[test]
fn probe_path_to_valid_chain_preserved() {
    let mut sp: ShortestPaths<i64> = ShortestPaths {
        dist: HashMap::new(),
        pred: HashMap::new(),
    };
    sp.dist.insert(1, 0.0);
    sp.dist.insert(2, 1.0);
    sp.dist.insert(3, 2.0);
    sp.pred.insert(2, 1);
    sp.pred.insert(3, 2);
    assert_eq!(sp.path_to(1, 3), Some(vec![1, 2, 3]));
    assert_eq!(sp.path_to(1, 1), Some(vec![1]));
    assert_eq!(sp.path_to(1, 99), None);
}

/// Lot 20, constat P3 n°1 — `dilworth_matching` (chemin de `max_antichain`
/// / `min_chain_cover`) ne doit pas paniquer sur un graphe incohérent avec
/// descendant **pendant** : `descendant_ids` s'appuie sur
/// `bfs_reachable_set` dont le contrat inclut les ids dangling dans le
/// résultat, donc `pos[&d]` paniquait (« no entry found for key ») alors
/// que `pos` ne contient que les ids réels du graphe. Atteignable depuis
/// l'API publique via le bypass documenté `get_mut(1).add_child(99)` (ou
/// une désérialisation non validée). Post-fix : les ids dangling sont
/// ignorés (`filter_map(pos.get)`), même résultat que le graphe cohérent
/// 1→2 : antichaîne `[2]`, couverture `[[1, 2]]`.
#[test]
fn probe_dilworth_dangling_descendant_never_panics() {
    let mut g: Graph = Graph::new();
    g.add_node(Node::new(1, "a"));
    g.add_node(Node::new(2, "b"));
    g.link(1, 2).unwrap();
    {
        let n1 = g.get_mut(1).expect("nœud 1 présent");
        n1.add_child(99); // enfant pendant : dans descendant_ids, absent de pos
    }
    let result = catch_unwind(std::panic::AssertUnwindSafe(|| {
        (g.max_antichain(), g.min_chain_cover())
    }));
    match result {
        Ok((a, cover)) => {
            assert_eq!(
                a,
                vec![2],
                "PROBE lot20: ids pendants ignorés → antichaîne [2], obtenu {a:?}"
            );
            assert_eq!(
                cover,
                vec![vec![1, 2]],
                "PROBE lot20: ids pendants ignorés → couverture [[1, 2]], obtenue {cover:?}"
            );
        }
        Err(_) => panic!(
            "PROBE lot20: max_antichain/min_chain_cover a paniqué (pos[&d] sur id dangling) au lieu d'ignorer l'id"
        ),
    }
}

/// Préservation lot 20 — graphe cohérent 1→2 (aucun id pendant) : le
/// résultat Dilworth est inchangé par le fix.
#[test]
fn probe_dilworth_coherent_graph_preserved() {
    let mut g: Graph = Graph::new();
    g.add_node(Node::new(1, "a"));
    g.add_node(Node::new(2, "b"));
    g.link(1, 2).unwrap();
    assert_eq!(g.max_antichain(), vec![2]);
    assert_eq!(g.min_chain_cover(), vec![vec![1, 2]]);
}
