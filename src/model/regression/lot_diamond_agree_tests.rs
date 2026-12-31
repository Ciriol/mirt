//! Anti-dérive (finding 2026-12-29, note vault 125) : épingle l'ACCORD
//! entre les deux détecteurs de diamants délibérément distincts de
//! mirt-core — `Graph::link_creates_diamond` (par lien : intersection
//! `anc(u)∪{u}` × `desc(v)∪{v}`, utilisé par `Multitree::check_link`
//! pour refuser une arête qui fermerait un diamant) et
//! `Graph::find_diamond` (global : DFS 3 couleurs ancré sur les
//! racines, utilisé par `check_global` / `check_invariants`). Une
//! correction appliquée à l'un sans l'autre (dérive) n'est détectée
//! nulle part ailleurs : ces tests échouent dans ce cas.
//!
//! Domaine de contrat commun : `check_link` (src/constraints.rs) teste
//! le cycle (`reaches(dest, origin)`) AVANT le diamant — on ne sonde
//! donc que des ajouts **acycliques** (`!g.reaches(v, u)`) sur des
//! graphes **sans diamant** (précondition assertée). Sous ces deux
//! préconditions, les deux détecteurs doivent rendre le même verdict
//! pour chaque paire candidate `(u, v)` : l'ajout `u -> v` crée un
//! diamant si et seulement si le détecteur global en trouve un sur le
//! graphe augmenté.

use super::super::*;
use crate::random::random_multitree;

/// Ajoute l'arête `u -> v` par bypass interne (même mécanique que les
/// fixtures existantes : `adj_mut_raw`, l'équivalent chantier A2 de
/// l'ancien `get_mut` + mutators `add_child`/`add_parent`), sans passer
/// par la validation de `link`.
fn bypass_link<Ix: IndexType>(g: &mut Graph<Multitree, Node<Ix>, (), Ix>, u: Ix, v: Ix) {
    g.adj_mut_raw(u).unwrap().children.push(v);
    g.adj_mut_raw(v).unwrap().parents.push(u);
}

/// Sonde une paire de graphes : énumère les paires ordonnées candidates
/// (u != v, pas d'arête déjà présente, ajout **acyclique** — domaine de
/// contrat de `check_link`, qui check le cycle AVANT le diamant), puis
/// pour chaque paire (échantillonnée au pas `stride` pour n >= 32) :
/// `link_creates_diamond(u, v)` doit prédire exactement ce que
/// `find_diamond()` observe sur le graphe augmenté de l'arête u -> v
/// (ajoutée par bypass). Retourne le nombre de paires sondées.
///
/// Précondition fail-closed assertée : le graphe doit être **sans
/// diamant** (sinon la sonde ne prouverait rien).
fn probe_graph(
    g: &Graph<Multitree, Node<i64>, (), i64>,
    n: usize,
    seed: u64,
    p: f64,
    label: &str,
) -> usize {
    assert!(
        g.find_diamond().is_none(),
        "précondition cassée : diamant présent ({label} seed={seed}, n={n}, p={p})"
    );
    let mut pairs: Vec<(i64, i64)> = Vec::new();
    for u in 1..=(n as i64) {
        for v in 1..=(n as i64) {
            if u != v && !g.has_child(u, v) && !g.reaches(v, u) {
                pairs.push((u, v));
            }
        }
    }
    // n = 32 : échantillonnage déterministe des paires (pas fixe) pour
    // garder le test bien sous 5 s ; n = 8/16 : toutes les paires.
    let stride = if n >= 32 { 8 } else { 1 };
    let mut checked = 0usize;
    for (u, v) in pairs.iter().copied().step_by(stride) {
        let per_link = g.link_creates_diamond(u, v);
        let mut g2 = g.clone();
        bypass_link(&mut g2, u, v);
        let global = g2.find_diamond().is_some();
        assert_eq!(
            per_link, global,
            "désaccord détecteurs ({label} u={u}, v={v}, seed={seed}, n={n}, p={p})"
        );
        checked += 1;
    }
    checked
}

/// Borne basse de couverture (arbitrage mainteneur 2026-12-29, Q2) :
/// 2760 paires sondées à la livraison (compte déterministe : seeds/n/p/
/// stride fixes). La borne attrape un effondrement SILENCIEUX de
/// couverture (filtre de paires ou stride rétréci) sans casser sur une
/// évolution légitime du générateur ou du PRNG — contrairement à un
/// compte exact pinné.
const MIN_PAIRES_SONDEES: usize = 2000;

/// Paramètres de la sonde seedée (partagés par les variantes dormante
/// et closure fraîche) : 4 seeds x 3 tailles x 2 densités = 24 graphes.
const SEEDS: [u64; 4] = [42, 7, 123, 2026];
const NS: [usize; 3] = [8, 16, 32];
const PS: [f64; 2] = [0.2, 0.5];

/// Sonde différentielle sur graphes seedés, closure **dormante** (chemin
/// on-the-fly de `link_creates_diamond`, lignes ~840-851) : le
/// générateur [`random_multitree`] construit sous contraintes
/// `Multitree` via `link` — chaque arête passe par `check_link` qui
/// refuse les diamants — donc le graphe est **sans diamant par
/// construction** (précondition ré-assertée dans `probe_graph`).
///
/// `add_node` marque la closure stale et rien ne la rebuild pendant la
/// construction : c'est bien le chemin on-the-fly qui est exercé ici.
/// La variante closure fraîche est le test suivant.
#[test]
fn diamond_detectors_agree_on_seeded_multitrees() {
    let mut checked = 0usize;
    for seed in SEEDS {
        for n in NS {
            for p in PS {
                let g = random_multitree::<i64>(n, p, seed);
                checked += probe_graph(&g, n, seed, p, "dormant");
            }
        }
    }
    assert!(
        checked >= MIN_PAIRES_SONDEES,
        "couverture effondrée : {checked} paires sondées (< {MIN_PAIRES_SONDEES})"
    );
}

/// Variante **closure fraîche** (arbitrage mainteneur 2026-12-29, Q1) :
/// mêmes 24 graphes seedés, mais `try_rebuild_closure()` est appelé
/// avant le sondage — `link_creates_diamond` prend alors son chemin
/// **closure fraîche** (maps `desc`/`anc` précalculées, lignes ~824-839),
/// qui est le fast path de production après un rebuild explicite
/// (check cycle O(1) en moyenne documenté). Cette variante épingle
/// l'accord de CE chemin avec `find_diamond`, closes la limite
/// documentée à la livraison de la sonde dormante seule.
///
/// Note : `find_diamond` n'utilise pas la closure (DFS sur les
/// enfants) et le bypass sur `g2` invalide sa closure sans effet sur
/// le verdict global — la propriété sondée reste bien définie.
#[test]
fn diamond_detectors_agree_on_seeded_multitrees_fresh_closure() {
    let mut checked = 0usize;
    for seed in SEEDS {
        for n in NS {
            for p in PS {
                let mut g = random_multitree::<i64>(n, p, seed);
                g.try_rebuild_closure().unwrap();
                checked += probe_graph(&g, n, seed, p, "fresh");
            }
        }
    }
    assert!(
        checked >= MIN_PAIRES_SONDEES,
        "couverture effondrée (fresh) : {checked} paires sondées (< {MIN_PAIRES_SONDEES})"
    );
}

/// Fixtures classiques construites à la main via l'API publique —
/// attendus vérifiés contre le comportement actuel de
/// `link_creates_diamond` et `find_diamond` (mêmes verdicts des deux
/// détecteurs, comme sur la sonde seedée).
#[test]
fn diamond_detectors_agree_on_classic_fixtures() {
    // (a) Chaîne 1 -> 2 -> 3, candidat 1 -> 3 : 1 atteint déjà 3 par
    // 1 -> 2 -> 3 ; l'arête directe donnerait deux chemins distincts
    // 1 ⇝ 3 (diamant).
    let mut g: Graph<Multitree, Node, ()> = Graph::new();
    for id in 1..=3 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.link(2, 3).unwrap();
    assert!(g.link_creates_diamond(1, 3));
    let mut g2 = g.clone();
    bypass_link(&mut g2, 1, 3);
    assert!(g2.find_diamond().is_some());

    // (b) Arbre 1 -> 2, 1 -> 3, candidat 2 -> 3 : deux chemins
    // distincts 1 ⇝ 3 (1 -> 3 direct et 1 -> 2 -> 3).
    let mut g: Graph<Multitree, Node, ()> = Graph::new();
    for id in 1..=3 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.link(1, 3).unwrap();
    assert!(g.link_creates_diamond(2, 3));
    let mut g2 = g.clone();
    bypass_link(&mut g2, 2, 3);
    assert!(g2.find_diamond().is_some());

    // (c) Deux chaînes disjointes 1 -> 2 et 3 -> 4, candidat 2 -> 3 :
    // le graphe résultant 1 -> 2 -> 3 -> 4 est une simple chaîne, sans
    // diamant — les deux détecteurs doivent rendre false / None.
    let mut g: Graph<Multitree, Node, ()> = Graph::new();
    for id in 1..=4 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.link(3, 4).unwrap();
    assert!(!g.link_creates_diamond(2, 3));
    let mut g2 = g.clone();
    bypass_link(&mut g2, 2, 3);
    assert!(g2.find_diamond().is_none());

    // (d) Candidat 3 -> 1 sur la chaîne 1 -> 2 -> 3 : EXCLU par la
    // précondition `!reaches(v, u)` — il créerait un cycle
    // (3 -> 1 -> 2 -> 3), pas un diamant. C'est le contrat de
    // `check_link` : cycle d'abord, diamant ensuite.
    let mut g: Graph<Multitree, Node, ()> = Graph::new();
    for id in 1..=3 {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    g.link(1, 2).unwrap();
    g.link(2, 3).unwrap();
    assert!(
        g.reaches(1, 3),
        "3 -> 1 créerait un cycle : hors du domaine de contrat sondé"
    );
    assert!(matches!(g.link(3, 1), Err(LinkError::Cycle)));
}
