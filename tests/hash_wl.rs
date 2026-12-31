//! Tests des empreintes WL (audit 2026-12-29 : le claim « WL-1 adequate »
//! de l'ancien `canonical_hash` est falsifié — contre-exemple n=4 et 70
//! collisions à n≤6 avec le raffinement « enfants-seulement »). Ces tests
//! concernent `wl_fingerprint*`, pas la nouvelle `canonical_form`.
//!
//! - **T1** (régression n=4) : `{1→3, 2→3, 4 isolé}` vs `{1→4, 2→3}` doivent
//!   avoir des hashes différents (ils collisionnaient avant le WL
//!   bidirectionnel) ;
//! - **T2** (canari de la limite de WL-1, n=8) : la paire biregulière
//!   C8 alterné vs 2×C4 alterné **collisionne par construction** pour tout
//!   WL-1 — ce test épingle la limite documentée ;
//! - **T3** (invariance documentée) : `wl_fingerprint` /
//!   `wl_fingerprint_fast` sont invariants sous renumérotation des ids et
//!   ordre d'insertion des liens (claim documenté, épinglé ici).
//!
//! API publique uniquement.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{HashMap, HashSet, VecDeque};

use mirt_core::constraints::Multitree;
use mirt_core::model::{Graph, Node};
use mirt_core::random::random_multitree;

/// Multitarbre depuis une liste d'arêtes `(origin, dest)` = `origin -> dest`,
/// tous les nœuds nommés `name` (pire cas pour le hash : noms identiques).
fn multitree_from(edges: &[(i64, i64)], n: i64, name: &str) -> Graph<Multitree> {
    let mut g: Graph<Multitree> = Graph::new();
    for id in 1..=n {
        g.add_node(Node::new(id, name));
    }
    for &(a, b) in edges {
        g.link(a, b)
            .expect("fixture link must stay a valid multitree link");
    }
    g
}

/// Multiset trié des in-degrés (oracle d'isomorphisme : invariant de degré).
fn sorted_in_degrees(g: &Graph<Multitree>) -> Vec<usize> {
    let mut d: Vec<usize> = g.all_ids().iter().map(|&id| g.parents(id).len()).collect();
    d.sort_unstable();
    d
}

/// Taille de la composante faiblement connexe contenant `start` (BFS sur
/// parents ∪ enfants, API publique uniquement).
fn weak_component_size(g: &Graph<Multitree>, start: i64) -> usize {
    let mut seen: HashSet<i64> = HashSet::new();
    let mut queue: VecDeque<i64> = VecDeque::from([start]);
    seen.insert(start);
    while let Some(id) = queue.pop_front() {
        if g.get(id).is_none() {
            continue;
        };
        for next in g.parents(id).iter().chain(g.children(id).iter()) {
            if seen.insert(*next) {
                queue.push_back(*next);
            }
        }
    }
    seen.len()
}

/// LCG 64 bits déterministe, local au test (Knuth), pour les permutations.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0
    }
    /// Uniforme dans `0..n` (n > 0).
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

// ─── T1 : régression du contre-exemple n=4 ─────────────────────────────────

/// Contre-exemple de l'audit 2026-12-29 : A = {1→3, 2→3, nœud 4 isolé} et
/// B = {1→4, 2→3}, noms identiques « x », sont des multitarbres valides non
/// isomorphes (in-degrés triés [0,0,0,2] vs [0,0,1,1]) — l'ancien raffinement
/// « enfants-seulement » leur donnait le même hash ; le WL bidirectionnel doit
/// les distinguer, en version complète comme en version rapide.
#[test]
fn t1_counter_example_n4_is_distinguished() {
    let a = multitree_from(&[(1, 3), (2, 3)], 4, "x");
    let b = multitree_from(&[(1, 4), (2, 3)], 4, "x");

    assert!(
        a.check_invariants().is_empty(),
        "A must be a valid multitree"
    );
    assert!(
        b.check_invariants().is_empty(),
        "B must be a valid multitree"
    );

    // Non isomorphes : multisets d'in-degrés triés différents.
    assert_eq!(sorted_in_degrees(&a), vec![0, 0, 0, 2]);
    assert_eq!(sorted_in_degrees(&b), vec![0, 0, 1, 1]);
    assert_ne!(sorted_in_degrees(&a), sorted_in_degrees(&b));

    assert_ne!(
        a.wl_fingerprint(),
        b.wl_fingerprint(),
        "wl_fingerprint must distinguish the n=4 counter-example (old children-only WL collided here)"
    );
    assert_ne!(
        a.wl_fingerprint_fast(),
        b.wl_fingerprint_fast(),
        "wl_fingerprint_fast must distinguish the n=4 counter-example"
    );
}

// ─── T2 : canari de la limite théorique de WL-1 (paire biregulière n=8) ─────

/// Canari de la limite de WL-1 : C8 alterné vs 2×C4 alterné (arêtes 1-based,
/// `(source, puits)` donc `link(a, b)` = a → b) sont des multitarbres valides
/// non isomorphes que **tout** WL-1 confond — y compris le WL bidirectionnel.
/// Limite documentée de WL-1 : tout WL-1 collisionne sur cette paire ; si la
/// méthode passe un jour à 2-WL ou labeling canonique, ce test doit être mis
/// à jour consciemment.
#[test]
fn t2_wl1_limit_biregular_pair_n8_still_collides() {
    let c8 = multitree_from(
        &[
            (1, 5),
            (2, 5),
            (2, 6),
            (3, 6),
            (3, 7),
            (4, 7),
            (4, 8),
            (1, 8),
        ],
        8,
        "x",
    );
    let two_c4 = multitree_from(
        &[
            (1, 5),
            (2, 5),
            (2, 6),
            (1, 6),
            (3, 7),
            (4, 7),
            (4, 8),
            (3, 8),
        ],
        8,
        "x",
    );

    assert!(c8.check_invariants().is_empty(), "C8 alterné must be valid");
    assert!(
        two_c4.check_invariants().is_empty(),
        "2×C4 alterné must be valid"
    );

    // Non isomorphes : la composante faiblement connexe de 1 couvre les 7
    // autres nœuds dans C8 (un seul cycle de 8), seulement 3 dans 2×C4
    // (deux cycles de 4). En orientation alternée chaque source n'a que 2
    // descendants directs, donc le witness 7-vs-3 est la composante connexe.
    assert_eq!(weak_component_size(&c8, 1), 8, "C8: one component of 8");
    assert_eq!(weak_component_size(&two_c4, 1), 4, "2×C4: component of 4");

    // Canari : les deux hashes DOIVENT rester égaux (limite WL-1 documentée).
    assert_eq!(
        c8.wl_fingerprint(),
        two_c4.wl_fingerprint(),
        "documented WL-1 limit: every WL-1 variant collides on the biregular n=8 pair"
    );
    assert_eq!(
        c8.wl_fingerprint_fast(),
        two_c4.wl_fingerprint_fast(),
        "documented WL-1 limit: every WL-1 variant collides on the biregular n=8 pair"
    );
}

// ─── T3 : invariance sous renumérotation d'ids et ordre d'insertion ─────────

/// Claim documenté « invariant under node-id renumbering » (épingle ici pour
/// la première fois) : sur `random_multitree` seedés, une permutation
/// déterministe des ids (LCG local) + un ordre d'insertion des liens mélangé
/// donnent le même graphe abstrait (mêmes noms) → mêmes hashes, en version
/// complète comme en version rapide.
#[test]
fn t3_hashes_invariant_under_id_renumbering_and_link_order() {
    for seed in 1..=10u64 {
        let g = random_multitree::<i64>(8, 0.5, seed);
        // Under the `unchecked` feature the generator's links are not
        // validated (diamonds possible): the renumbering invariance tested
        // here holds for any graph (the hash is a pure function of the
        // abstract graph), so only the validity precondition is gated.
        #[cfg(not(feature = "unchecked"))]
        assert!(
            g.check_invariants().is_empty(),
            "random_multitree must be valid (seed {seed})"
        );

        let ids = g.all_ids();
        let mut lcg = Lcg(seed ^ 0x9E37_79B9_7F4A_7C15);

        // Permutation déterministe des ids (Fisher-Yates + LCG).
        let mut perm = ids.clone();
        for i in (1..perm.len()).rev() {
            let j = lcg.below(i as u64 + 1) as usize;
            perm.swap(i, j);
        }
        let new_id: HashMap<i64, i64> = ids.iter().copied().zip(perm.iter().copied()).collect();

        // Arêtes (origin -> dest) du graphe d'origine.
        let mut edges: Vec<(i64, i64)> = Vec::new();
        for &id in &ids {
            for &c in g.children(id) {
                edges.push((id, c));
            }
        }
        // Ordre d'insertion des liens mélangé (même LCG).
        for i in (1..edges.len()).rev() {
            let j = lcg.below(i as u64 + 1) as usize;
            edges.swap(i, j);
        }

        // Reconstruction : mêmes noms, ids permutés, nœuds et liens insérés
        // dans un ordre mélangé.
        let mut h: Graph<Multitree> = Graph::new();
        for &old in &perm {
            let name = g.get(old).expect("id from all_ids").name.clone();
            h.add_node(Node::new(new_id[&old], name));
        }
        for &(a, b) in &edges {
            h.link(new_id[&a], new_id[&b])
                .expect("relabeled multitree link must stay valid");
        }

        assert_eq!(
            g.wl_fingerprint(),
            h.wl_fingerprint(),
            "wl_fingerprint must be invariant under id renumbering (seed {seed})"
        );
        assert_eq!(
            g.wl_fingerprint_fast(),
            h.wl_fingerprint_fast(),
            "wl_fingerprint_fast must be invariant under id renumbering (seed {seed})"
        );
    }
}

// ─── T4 : oracle d'énumération exhaustive (n ≤ 5) ──────────────────────────

/// Paires d'arêtes avant `(u, v)` avec `u < v` (0-based), ordre
/// lexicographique — l'énumération par masque parcourt tous les sous-ensembles.
fn forward_pairs(n: usize) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    for u in 0..n {
        for v in (u + 1)..n {
            pairs.push((u, v));
        }
    }
    pairs
}

/// Construit le multitarbre du sous-ensemble `mask` (tous les nœuds nommés
/// « x » = pire cas pour le hash) ; retourne `None` si le sous-ensemble
/// n'est pas un multitarbre valide. Double filtre, pour rester exact sous
/// toutes les configurations de features :
/// - features checked : `link` refuse tout lien créant un diamant (l'orientation
///   avant i<j garantit l'acyclicité, donc un refus = diamant ; la validity
///   est monotone — un diamant créé ne peut pas être retiré) ;
/// - feature `unchecked` : `link` ne valide plus, le filtre est assuré par
///   [`Graph::check_invariants`] (oracle de validité explicite de l'audit
///   2026-12-29 : acyclicité, absence de diamants, chemin unique).
fn try_multitree(n: usize, pairs: &[(usize, usize)], mask: u64) -> Option<Graph<Multitree>> {
    let mut g: Graph<Multitree> = Graph::new();
    for id in 1..=n {
        g.add_node(Node::new(id as i64, "x"));
    }
    for (k, &(u, v)) in pairs.iter().enumerate() {
        if mask & (1u64 << k) != 0 && g.link(u as i64 + 1, v as i64 + 1).is_err() {
            return None;
        }
    }
    if g.check_invariants().is_empty() {
        Some(g)
    } else {
        None
    }
}

/// Prochaine permutation lexicographique ; retourne `false` après la dernière.
fn next_permutation(p: &mut [usize]) -> bool {
    let n = p.len();
    if n < 2 {
        return false;
    }
    let mut i = n - 2;
    while p[i] >= p[i + 1] {
        if i == 0 {
            return false;
        }
        i -= 1;
    }
    let mut j = n - 1;
    while p[j] <= p[i] {
        j -= 1;
    }
    p.swap(i, j);
    p[i + 1..].reverse();
    true
}

/// Représentant de classe d'isomorphisme : masque d'adjacence minimal sur
/// toutes les permutations des nœuds (noms identiques → seules les arêtes
/// comptent). Bit `u*n + v` = arête u→v (0-based) ; n ≤ 6 tient dans u64.
fn iso_representative(n: usize, pairs: &[(usize, usize)], mask: u64) -> u64 {
    let edges: Vec<(usize, usize)> = pairs
        .iter()
        .enumerate()
        .filter(|(k, _)| mask & (1u64 << k) != 0)
        .map(|(_, &e)| e)
        .collect();
    let mut perm: Vec<usize> = (0..n).collect();
    let mut best = u64::MAX;
    loop {
        let mut m = 0u64;
        for &(u, v) in &edges {
            m |= 1u64 << (perm[u] * n + perm[v]);
        }
        best = best.min(m);
        if !next_permutation(&mut perm) {
            break;
        }
    }
    best
}

/// **Oracle le plus fort du chantier WL** : énumération exhaustive de tous
/// les multitarbres à `n` nœuds étiquetés (arêtes avant i<j, noms identiques),
/// groupés par classe d'isomorphisme (représentant = masque minimal sur toutes
/// les permutations — calcul indépendant du code de hash). Vérifie :
/// - **invariance intra-classe** : tous les membres d'une classe ont le même
///   hash (sinon le hash dépend de l'étiquetage) ;
/// - **adéquation inter-classes** : deux classes distinctes ont des hashes
///   distincts — **0 collision**, pour `wl_fingerprint` **et**
///   `wl_fingerprint_fast`.
///
/// Comptages épinglés contre l'audit 2026-12-29 : n=4 → 39 multitarbres /
/// 15 classes ; n=5 → 326 / 52. Avec l'ancien raffinement « enfants-seul »
/// ce test échouait (1 collision à n=4, 8 à n=5) ; le WL bidirectionnel
/// donne 0 collision. Borne assumée : n ≤ 5 pour garder le test rapide en
/// mode debug (n=6 = 3941 multitarbres / 215 classes, mesuré en probe) ;
/// la limite théorique de WL-1 reste documentée par le canari T2 (n=8).
#[test]
fn t4_exhaustive_enumeration_oracle_zero_collision_up_to_n5() {
    // (n, multitarbres valides attendus, classes d'iso attendues)
    for &(n, expected_graphs, expected_classes) in
        &[(4usize, 39usize, 15usize), (5usize, 326usize, 52usize)]
    {
        let pairs = forward_pairs(n);
        let mut classes: HashMap<u64, (u64, u64)> = HashMap::new();
        let mut total = 0usize;
        for mask in 0..(1u64 << pairs.len()) {
            let Some(g) = try_multitree(n, &pairs, mask) else {
                continue;
            };
            total += 1;
            let rep = iso_representative(n, &pairs, mask);
            let entry = (g.wl_fingerprint(), g.wl_fingerprint_fast());
            match classes.entry(rep) {
                std::collections::hash_map::Entry::Occupied(e) => {
                    assert_eq!(
                        *e.get(),
                        entry,
                        "n={n} mask={mask:#x}: hash must be invariant within an iso class"
                    );
                }
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert(entry);
                }
            }
        }
        assert_eq!(
            total, expected_graphs,
            "n={n}: enumeration must reproduce the audit count"
        );
        assert_eq!(
            classes.len(),
            expected_classes,
            "n={n}: iso class count must reproduce the audit count"
        );
        let full: HashSet<u64> = classes.values().map(|&(h, _)| h).collect();
        let fast: HashSet<u64> = classes.values().map(|&(_, h)| h).collect();
        assert_eq!(
            full.len(),
            classes.len(),
            "n={n}: wl_fingerprint must distinguish all iso classes (0 collision)"
        );
        assert_eq!(
            fast.len(),
            classes.len(),
            "n={n}: wl_fingerprint_fast must distinguish all iso classes (0 collision)"
        );
    }
}
