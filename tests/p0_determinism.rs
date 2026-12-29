//! Phase-0 probes — MR-5 « déterminisme » (backlog note 119, findings
//! D1+D2+D3) + sondes P5 (revue 2026-12-29, constats MAJEUR centrality /
//! community, findings D4+D5).
//!
//! Cinq sites où le résultat dépend de l'ordre d'itération **randomisé** des
//! HashMap (graine `RandomState` tirée à chaque construction) :
//!
//! - **D1** — `dag_longest_path` / `dag_longest_path_weighted` choisissent le
//!   nœud terminal via `dist.iter().max_by(total_cmp)` : en cas d'égalité de
//!   coût maximal, le témoin `end` (donc le chemin) dépend de l'ordre
//!   d'itération. `dag_longest_path_length` accumule le max par `fold` avec
//!   `>=` : ordre-dépendant dès qu'un coût **NaN** entre en jeu (`NaN >= x`
//!   et `x >= NaN` sont tous deux faux).
//! - **D2** — `meld` assigne les ids frais aux nœuds en conflit en itérant
//!   `other.nodes()` (HashMap) : l'affectation id frais ↔ nœud varie selon le
//!   processus.
//! - **D3** — `modularity` accumule `q += ...` (flottants, addition non
//!   associative) dans l'ordre d'itération de la HashMap `d` : l'arrondi
//!   final peut varier selon le processus.
//! - **D4** — `harmonic_centrality` somme les `1/d(u→v)` en itérant la
//!   HashMap `dist` renvoyée par `ancestor_distances` (RandomState frais à
//!   chaque appel) : l'arrondi flottant varie au bit près d'un appel à l'autre
//!   **dans le même processus** (~15 % des appels mesurés par la revue).
//! - **D5** — `modularity` construit le témoin d'erreur `UnknownNodes` en
//!   itérant les clés de la HashMap `partition` fournie par l'appelant :
//!   l'ordre du `Vec` d'erreur dépend du `RandomState` de cette map.
//!
//! Phase 0 record : écrites contre le code NON corrigé (master `250b119`) —
//! les probes D1a/D1b/D1c/D2 ci-dessous ÉCHOUENT (valeurs distinctes sur N
//! runs) ; le fix de cette même MR (itération triée + tie-break canonique
//! « plus petit id » + `total_cmp`) les rend vertes et **stables**. Les probes
//! de préservation passent avant ET après. Les sondes D4/D5 (P5) sont écrites
//! contre le code NON corrigé pour ces deux constats : elles ÉCHOUENT tant que
//! la somme / le témoin itèrent encore dans l'ordre HashMap.
//!
//! Note méthodologique : la non-déterminisme pré-fix est **probabiliste**
//! (graine aléatoire par HashMap) — chaque probe boucle 30-40 constructions
//! fraîches pour rendre l'échec quasi certain (20 000 appels pour D4), et le
//! record phase-0 consigne le nombre de valeurs distinctes réellement observé.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::hash::Hash;

use mirt_core::ModularityError;
use mirt_core::constraints::{Dag, Multitree};
use mirt_core::model::{Graph, Node};
use mirt_core::random::random_dag;

fn distinct_count<T: Eq + Hash>(items: &[T]) -> usize {
    items.iter().collect::<std::collections::HashSet<_>>().len()
}

/// D1 — DAG avec égalité de coût maximal : deux chaînes disjointes 1→2 et
/// 3→4 (coût 1 par arête). `dist` = {1:0, 2:1, 3:0, 4:1} → le max 1 est
/// partagé par les nœuds 2 et 4.
fn tied_dag() -> Graph<Dag, Node, f64> {
    let mut g: Graph<Dag, Node, f64> = Graph::new();
    for id in [1, 2, 3, 4] {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link_weighted(1, 2, 1.0).unwrap();
    g.link_weighted(3, 4, 1.0).unwrap();
    g
}

/// D1a — `dag_longest_path` : le témoin (chemin) doit être identique sur des
/// constructions fraîches répétées. Pré-fix, l'égalité de coût est départagée
/// par l'ordre HashMap → chemins [1,2] ou [3,4] selon le run.
#[test]
fn probe_d1a_longest_path_tie_witness_deterministic() {
    let mut seen: Vec<(Vec<i64>, u64)> = Vec::new();
    for _ in 0..30 {
        let g = tied_dag(); // HashMaps fraîches → graines RandomState différentes
        let (path, total) = g.dag_longest_path(None, |_, _| 1.0).unwrap();
        seen.push((path, total.to_bits()));
    }
    let distinct = distinct_count(&seen);
    assert!(
        distinct == 1,
        "PROBE D1a: {distinct} témoins distincts sur 30 runs (égalité départagée par l'ordre HashMap) : {seen:?}"
    );
    // Post-fix : tie-break canonique « plus petit id » → end=2 → chemin [1,2].
    assert_eq!(
        seen[0],
        (vec![1, 2], 1.0f64.to_bits()),
        "PROBE D1a: témoin canonique attendu ([1,2], 1.0)"
    );
}

/// D1b — même égalité sur `dag_longest_path_weighted` (poids stockés).
#[test]
fn probe_d1b_longest_path_weighted_tie_witness_deterministic() {
    let mut seen: Vec<(Vec<i64>, u64)> = Vec::new();
    for _ in 0..30 {
        let g = tied_dag();
        let (path, total) = g.dag_longest_path_weighted(None).unwrap();
        seen.push((path, total.to_bits()));
    }
    let distinct = distinct_count(&seen);
    assert!(
        distinct == 1,
        "PROBE D1b: {distinct} témoins distincts sur 30 runs : {seen:?}"
    );
    assert_eq!(
        seen[0],
        (vec![1, 2], 1.0f64.to_bits()),
        "PROBE D1b: témoin canonique attendu ([1,2], 1.0)"
    );
}

/// D1c — `dag_longest_path_length` avec coût **NaN** : la relaxation insère
/// NaN (`dist.get(v)` absent → `better = true`), puis le fold pré-fix avec
/// `>=` est faux des deux côtés avec NaN → le max dépend de l'ordre
/// d'itération. Fix MR-5 : `total_cmp` (ordre total). Fix lot 20 constat P2-2 :
/// les coûts non finis (NaN inclus) sont désormais **ignorés** (fail-closed,
/// comme `dijkstra`/`astar`) — la relaxation ne retient que l'entrée du
/// départ, le résultat est `Some(0.0)`, déterministe sur les 30 runs.
#[test]
fn probe_d1c_longest_path_length_nan_deterministic() {
    let mut seen: Vec<u64> = Vec::new();
    for _ in 0..30 {
        let g = tied_dag();
        let total = g.dag_longest_path_length(Some(1), |_, _| f64::NAN).unwrap();
        seen.push(total.to_bits());
    }
    let distinct = distinct_count(&seen);
    assert!(
        distinct == 1,
        "PROBE D1c: {distinct} valeurs distinctes sur 30 runs avec coût NaN : {seen:?}"
    );
    assert_eq!(
        seen[0],
        0.0f64.to_bits(),
        "PROBE D1c: coûts non finis ignorés (fail-closed, P2-2) → Some(0.0) déterministe"
    );
}

/// D2 — fixture `meld` : `self` = {1,2} avec lien 1→2 ; `other` = {1,2,3}
/// avec lien 1→3. Les nœuds 1 et 2 de `other` sont en conflit → ids frais 4
/// et 5 (`next_fresh` = max(2,3)+1 = 4). Pré-fix, l'affectation 4/5 aux
/// nœuds other-1/other-2 dépend de l'ordre HashMap de `other.nodes()`.
fn meld_fixture() -> (Graph<Multitree, Node, ()>, Graph<Multitree, Node, ()>) {
    let mut this: Graph<Multitree, Node, ()> = Graph::new();
    this.add_node(Node::new(1, "self-1"));
    this.add_node(Node::new(2, "self-2"));
    this.link(1, 2).unwrap();

    let mut other: Graph<Multitree, Node, ()> = Graph::new();
    other.add_node(Node::new(1, "other-1"));
    other.add_node(Node::new(2, "other-2"));
    other.add_node(Node::new(3, "other-3"));
    other.link(1, 3).unwrap();
    (this, other)
}

/// D2 — `meld` : l'affectation des ids frais doit être identique sur des
/// constructions fraîches répétées. Post-fix : ids frais assignés par id
/// original croissant → other-1→4, other-2→5, other-3 garde 3.
#[test]
fn probe_d2_meld_fresh_ids_deterministic() {
    let mut seen: Vec<Vec<(i64, String)>> = Vec::new();
    for _ in 0..30 {
        let (mut this, other) = meld_fixture();
        this.meld(&other).unwrap();
        let mut snap: Vec<(i64, String)> = this
            .all_ids()
            .iter()
            .map(|&id| (id, this.get(id).unwrap().name.clone()))
            .collect();
        snap.sort_unstable();
        seen.push(snap);
    }
    let distinct = distinct_count(&seen);
    assert!(
        distinct == 1,
        "PROBE D2: {distinct} affectations d'ids frais distinctes sur 30 runs : {seen:?}"
    );
    let snap = &seen[0];
    let name_of =
        |id: i64| -> Option<&str> { snap.iter().find(|(i, _)| *i == id).map(|(_, n)| n.as_str()) };
    assert_eq!(
        name_of(4),
        Some("other-1"),
        "PROBE D2: other-1 devrait recevoir l'id frais 4"
    );
    assert_eq!(
        name_of(5),
        Some("other-2"),
        "PROBE D2: other-2 devrait recevoir l'id frais 5"
    );
    assert_eq!(
        name_of(3),
        Some("other-3"),
        "PROBE D2: other-3 (sans conflit) garde son id"
    );
}

/// D3 — fixture `modularity` : 20 communautés de tailles 1..=20 (chaînes
/// intra-communauté + liens inter) → termes de magnitudes très variées pour
/// maximiser la sensibilité de l'arrondi flottant à l'ordre d'accumulation.
fn modularity_fixture() -> (Graph<Dag, Node, ()>, HashMap<i64, usize>) {
    let mut g: Graph<Dag, Node, ()> = Graph::new();
    let mut partition: HashMap<i64, usize> = HashMap::new();
    let mut id: i64 = 0;
    let mut first_of: Vec<i64> = Vec::new();
    let mut last_of: Vec<i64> = Vec::new();
    for c in 0..20usize {
        let size = c + 1;
        let mut prev: Option<i64> = None;
        for _ in 0..size {
            id += 1;
            g.add_node(Node::new(id, format!("n{id}")));
            partition.insert(id, c);
            if let Some(p) = prev {
                g.link(p, id).unwrap(); // chaîne intra-communauté (i < j → DAG)
            }
            if prev.is_none() {
                first_of.push(id);
            }
            prev = Some(id);
        }
        last_of.push(prev.unwrap());
    }
    // Liens inter-communautés (dernier de c → premier de c+1) : degrés variés.
    for c in 0..19usize {
        g.link(last_of[c], first_of[c + 1]).unwrap();
    }
    (g, partition)
}

/// D3 — `modularity` : la somme flottante doit être bit-identique sur des
/// constructions fraîches répétées. Pré-fix, l'ordre HashMap de `d` peut
/// changer l'arrondi (probabiliste : le record phase-0 consigne le nombre de
/// valeurs distinctes réellement observé sur cette fixture).
#[test]
fn probe_d3_modularity_deterministic() {
    let mut seen: Vec<u64> = Vec::new();
    for _ in 0..40 {
        let (g, partition) = modularity_fixture(); // HashMaps fraîches à chaque run
        let q = g.modularity(&partition).unwrap();
        seen.push(q.to_bits());
    }
    let distinct = distinct_count(&seen);
    assert!(
        distinct == 1,
        "PROBE D3: {distinct} valeurs de modularity distinctes sur 40 runs (somme flottante dans l'ordre HashMap) : {seen:?}"
    );
}

// ---------------------------------------------------------------------------
// Préservations (vertes pré- ET post-fix)
// ---------------------------------------------------------------------------

/// Préservation D1 — maximum **unique** (pas d'égalité) : le résultat est
/// déjà déterministe pré-fix et doit rester identique post-fix.
#[test]
fn probe_preservation_d1_unique_max() {
    let mut g: Graph<Dag, Node, f64> = Graph::new();
    for id in [1, 2, 3] {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link_weighted(1, 2, 1.0).unwrap();
    g.link_weighted(2, 3, 1.0).unwrap();
    let (path, total) = g.dag_longest_path(None, |_, _| 1.0).unwrap();
    assert_eq!(path, vec![1, 2, 3]);
    assert_eq!(total, 2.0);
    let (path_w, total_w) = g.dag_longest_path_weighted(None).unwrap();
    assert_eq!(path_w, vec![1, 2, 3]);
    assert_eq!(total_w, 2.0);
    assert_eq!(g.dag_longest_path_length(None, |_, _| 1.0), Some(2.0));
}

/// Préservation D2 — `meld` **sans conflit** d'ids (espaces disjoints) :
/// déjà déterministe pré-fix, inchangé post-fix.
#[test]
fn probe_preservation_d2_meld_no_conflict() {
    let mut this: Graph<Multitree, Node, ()> = Graph::new();
    this.add_node(Node::new(1, "self-1"));
    this.add_node(Node::new(2, "self-2"));
    this.link(1, 2).unwrap();
    let mut other: Graph<Multitree, Node, ()> = Graph::new();
    other.add_node(Node::new(10, "other-10"));
    other.add_node(Node::new(11, "other-11"));
    other.link(10, 11).unwrap();

    this.meld(&other).unwrap();
    assert_eq!(this.all_ids(), vec![1, 2, 10, 11]);
    assert!(this.has_child(1, 2));
    assert!(this.has_child(10, 11));
    assert_eq!(this.get(10).unwrap().name, "other-10");
}

/// Préservation D3 — `modularity` sur un graphe trivial (une arête, une
/// communauté) : q = 1 - (2/2)² = 0.0, déjà déterministe pré-fix.
#[test]
fn probe_preservation_d3_modularity_trivial() {
    let mut g: Graph<Dag, Node, ()> = Graph::new();
    g.add_node(Node::new(1, "a"));
    g.add_node(Node::new(2, "b"));
    g.link(1, 2).unwrap();
    let mut partition: HashMap<i64, usize> = HashMap::new();
    partition.insert(1, 0);
    partition.insert(2, 0);
    let q = g.modularity(&partition).unwrap();
    assert_eq!(
        q.to_bits(),
        0.0f64.to_bits(),
        "PROBE preservation D3: q != 0.0"
    );
}

// ---------------------------------------------------------------------------
// P5 — sondes D4/D5 (revue 2026-12-29 : constats MAJEUR « harmonic_centrality
// non bit-reproductible » et « témoin UnknownNodes non déterministe »)
// ---------------------------------------------------------------------------

/// D4 — fixture `harmonic_centrality` : DAG aléatoire à 20 nœuds (seed 7) —
/// chaque nœud a plusieurs ancêtres à distances variées, donc des termes
/// `1/d` de magnitudes variées : la somme flottante y est très sensible à
/// l'ordre d'accumulation.
fn harmonic_fixture() -> Graph<Dag, Node, ()> {
    random_dag(20, 0.25, 7)
}

/// D4 — `harmonic_centrality` : les scores doivent être **bit-identiques** sur
/// 20 000 appels successifs dans le même processus. Pré-fix, la somme itère
/// la HashMap `dist` (RandomState frais à chaque appel d'`ancestor_distances`)
/// → la revue 2026-12-29 a mesuré ~15 % d'appels différant au bit. Post-fix :
/// somme accumulée par id croissant (`all_ids()` est trié) → 0 différence.
#[test]
fn probe_d4_harmonic_centrality_bit_reproducible() {
    let g = harmonic_fixture();
    let ids = g.all_ids();
    let mut seen: Vec<Vec<(i64, u64)>> = Vec::new();
    for _ in 0..20_000 {
        let h = g.harmonic_centrality(); // HashMaps fraîches à chaque appel
        // snapshot bit-à-bit, trié par id (indépendant de l'ordre HashMap de h)
        let mut snap: Vec<(i64, u64)> = h.iter().map(|(&id, &v)| (id, v.to_bits())).collect();
        snap.sort_unstable();
        seen.push(snap);
    }
    let distinct = distinct_count(&seen);
    assert!(
        distinct == 1,
        "PROBE D4: {distinct} snapshots bit-à-bit distincts sur 20 000 appels \
         (somme flottante accumulée dans l'ordre HashMap de `dist`) ; \
         5 premiers : {:?}",
        &seen[..5]
    );
    // le snapshot couvre bien tous les nœuds du graphe
    assert_eq!(seen[0].len(), ids.len());
}

/// D5 — fixture `modularity` avec **8 ids inconnus** : la partition couvre les
/// 5 nœuds du graphe plus 8 ids fantômes (insérés dans un ordre quelconque).
fn unknown_nodes_fixture() -> (Graph<Dag, Node, ()>, HashMap<i64, usize>) {
    let mut g: Graph<Dag, Node, ()> = Graph::new();
    for id in 1..=5i64 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.link(2, 3).unwrap();
    g.link(3, 4).unwrap();
    g.link(4, 5).unwrap();
    let mut partition: HashMap<i64, usize> = HashMap::new();
    for id in 1..=5i64 {
        partition.insert(id, 0);
    }
    for &u in &[108i64, 101, 110, 105, 102, 109, 106, 103] {
        partition.insert(u, 1);
    }
    (g, partition)
}

/// D5 — `modularity` : le témoin `UnknownNodes` doit être identique — et trié
/// par id croissant — sur des constructions fraîches répétées. Pré-fix, il
/// est collecté en itérant `partition.keys()` (HashMap de l'appelant) →
/// l'ordre du `Vec` varie selon le RandomState (10 ordres distincts sur 10
/// exécutions mesuré par la revue 2026-12-29).
#[test]
fn probe_d5_unknown_nodes_witness_sorted_deterministic() {
    let mut seen: Vec<Vec<i64>> = Vec::new();
    for _ in 0..40 {
        let (g, partition) = unknown_nodes_fixture(); // HashMap fraîche à chaque run
        match g.modularity(&partition) {
            Err(ModularityError::UnknownNodes(ids)) => seen.push(ids),
            other => panic!("PROBE D5: UnknownNodes attendu, reçu {other:?}"),
        }
    }
    let distinct = distinct_count(&seen);
    assert!(
        distinct == 1,
        "PROBE D5: {distinct} ordres de témoin distincts sur 40 runs \
         (ordre d'itération HashMap de `partition.keys()`) ; 5 premiers : {:?}",
        &seen[..5]
    );
    assert_eq!(
        seen[0],
        vec![101, 102, 103, 105, 106, 108, 109, 110],
        "PROBE D5: le témoin UnknownNodes doit être trié par id croissant"
    );
}
