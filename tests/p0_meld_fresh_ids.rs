//! Phase-0 probes — MR F8 « ids frais de meld / duplicate_subtree » (backlog
//! note 119, finding F8, arbitré « option b — espace Ix » le 2026-12-29).
//!
//! **F8 (PROUVÉ)** — `meld` et `duplicate_subtree` calculent les ids frais
//! via `to_usize`/`from_usize` : `to_usize` **wrappe** les ids négatifs
//! (`-1i64 as usize` = `usize::MAX`, `src/index.rs`) et `from_usize`
//! **sature** au max du type. Conséquences sur le code non corrigé :
//! - id négatif présent → `next_fresh` = `usize::MAX` qui n'avance plus →
//!   **tous** les ids frais valent `Ix::MAX` ;
//! - `max_id == Ix::MAX` (même strictement positif) → `max + 1` sature →
//!   l'id frais collisionne avec le nœud existant ;
//! - `add_node_raw` = `HashMap::insert` inconditionnel → la collision
//!   **remplace silencieusement** le nœud existant : perte de nœuds/payloads
//!   avec `Ok(())` retourné (ou `SelfLoop` quand un lien est remappé sur
//!   lui-même, ou panic « add with overflow » en debug dans
//!   `duplicate_subtree`).
//!
//! Comportement attendu après fix (option b actée) : ids frais calculés en
//! **espace Ix** (max sur `Ix: Ord` + successeurs croissants), toujours
//! strictement au-dessus de tous les ids présents ; si l'espace d'ids est
//! épuisé (`max == Ix::MAX`) ou incalculable (max ≥ 0 non représentable en
//! `usize`, cas 32-bit exotique) → `LinkError::IdSpaceExhausted` fail-closed,
//! graphe inchangé (atomicité de la transaction).
//!
//! Phase 0 record : écrites contre le code NON corrigé (master `4fbea8a`,
//! post MR-5) — F8a/F8b/F8c/F8d/F8f/F8g/F8i ÉCHOUENT (perte silencieuse,
//! SelfLoop ou panic) ; F8e (préservation) passe avant ET après.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use mirt_core::{Graph, LinkError, Multitree, Node};

fn names_of(g: &Graph<Multitree, Node, ()>) -> Vec<String> {
    let mut v: Vec<String> = g
        .all_ids()
        .iter()
        .map(|&id| g.get(id).unwrap().name.clone())
        .collect();
    v.sort();
    v
}

/// F8a — `meld`, 1 conflit, id négatif présent + `i64::MAX` dans `self`.
/// Post-fix : `IdSpaceExhausted` (max == Ix::MAX), graphe inchangé.
/// Pré-fix : `Ok` avec perte silencieuse — le payload « self-max » est
/// écrasé par « other-minus1 » (id frais `i64::MAX` en collision).
#[test]
fn probe_f8a_meld_exhausted_negative_id() {
    let mut this: Graph<Multitree, Node, ()> = Graph::new();
    this.add_node(Node::new(-1, "self-minus1"));
    this.add_node(Node::new(i64::MAX, "self-max"));

    let mut other: Graph<Multitree, Node, ()> = Graph::new();
    other.add_node(Node::new(-1, "other-minus1"));

    let err = this.meld(&other).unwrap_err();
    assert!(
        matches!(err, LinkError::IdSpaceExhausted { max_id } if max_id == i64::MAX),
        "PROBE F8a: IdSpaceExhausted{{max_id: i64::MAX}} attendu, obtenu {err:?}"
    );
    // Atomicité : graphe strictement inchangé.
    assert_eq!(
        this.all_ids().len(),
        2,
        "PROBE F8a: graphe modifié sur erreur"
    );
    assert_eq!(
        names_of(&this),
        vec!["self-max", "self-minus1"],
        "PROBE F8a: payload modifié sur erreur"
    );
}

/// F8b — `meld`, 2 conflits sur ids négatifs, sans liens.
/// Post-fix : `Ok`, 4 nœuds — ids frais 0 et 1 (max Ix = -1 < 0 → départ à 0),
/// affectés par id original croissant (-2→0, -1→1).
/// Pré-fix : `Ok` avec 3 nœuds — « other-minus2 » perdu (les 2 ids frais
/// valent tous deux `i64::MAX`, le 2e `insert` remplace le 1er).
#[test]
fn probe_f8b_meld_double_conflict_negative_ids() {
    let mut this: Graph<Multitree, Node, ()> = Graph::new();
    this.add_node(Node::new(-2, "self-minus2"));
    this.add_node(Node::new(-1, "self-minus1"));

    let mut other: Graph<Multitree, Node, ()> = Graph::new();
    other.add_node(Node::new(-2, "other-minus2"));
    other.add_node(Node::new(-1, "other-minus1"));

    this.meld(&other).unwrap();

    let ids = this.all_ids();
    assert_eq!(
        ids.len(),
        4,
        "PROBE F8b: {} nœud(s) au lieu de 4, ids={ids:?}, names={:?}",
        ids.len(),
        names_of(&this)
    );
    assert_eq!(
        names_of(&this),
        vec!["other-minus1", "other-minus2", "self-minus1", "self-minus2"],
        "PROBE F8b: payload perdu"
    );
    // Affectation déterministe : -2→0, -1→1 (ordre croissant, D2 préservé).
    assert_eq!(
        this.get(0).unwrap().name,
        "other-minus2",
        "PROBE F8b: -2 devrait mapper sur 0"
    );
    assert_eq!(
        this.get(1).unwrap().name,
        "other-minus1",
        "PROBE F8b: -1 devrait mapper sur 1"
    );
    assert!(this.check_invariants().is_empty(), "PROBE F8b: invariants");
}

/// F8c — `meld`, ids **strictement positifs**, `max_id == i64::MAX` dans
/// `self`. Post-fix : `IdSpaceExhausted`, graphe inchangé.
/// Pré-fix : `Ok` avec perte silencieuse (saturation de `max + 1`).
#[test]
fn probe_f8c_meld_exhausted_positive_ids() {
    let mut this: Graph<Multitree, Node, ()> = Graph::new();
    this.add_node(Node::new(1, "self-1"));
    this.add_node(Node::new(i64::MAX, "self-max"));

    let mut other: Graph<Multitree, Node, ()> = Graph::new();
    other.add_node(Node::new(1, "other-1"));

    let err = this.meld(&other).unwrap_err();
    assert!(
        matches!(err, LinkError::IdSpaceExhausted { max_id } if max_id == i64::MAX),
        "PROBE F8c: IdSpaceExhausted{{max_id: i64::MAX}} attendu, obtenu {err:?}"
    );
    assert_eq!(
        this.all_ids().len(),
        2,
        "PROBE F8c: graphe modifié sur erreur"
    );
    assert_eq!(
        names_of(&this),
        vec!["self-1", "self-max"],
        "PROBE F8c: payload modifié sur erreur"
    );
}

/// F8d — `meld` en `u16`, `max_id == u16::MAX`. Post-fix :
/// `IdSpaceExhausted`, graphe inchangé. Pré-fix : `Ok` avec perte.
#[test]
fn probe_f8d_meld_exhausted_u16() {
    let mut this: Graph<Multitree, Node<u16>, (), u16> = Graph::new();
    this.add_node(Node::new(1u16, "self-1"));
    this.add_node(Node::new(u16::MAX, "self-max"));

    let mut other: Graph<Multitree, Node<u16>, (), u16> = Graph::new();
    other.add_node(Node::new(1u16, "other-1"));

    let err = this.meld(&other).unwrap_err();
    assert!(
        matches!(err, LinkError::IdSpaceExhausted { max_id } if max_id == u16::MAX),
        "PROBE F8d: IdSpaceExhausted{{max_id: u16::MAX}} attendu, obtenu {err:?}"
    );
    assert_eq!(
        this.all_ids().len(),
        2,
        "PROBE F8d: graphe modifié sur erreur"
    );
}

/// F8e — préservation : fixture D2 (ids positifs nominaux). Verte avant ET
/// après : ids frais 4 et 5 (max + 1, max + 2), other-1→4, other-2→5.
#[test]
fn probe_f8e_preservation_meld_positive_ids() {
    let mut this: Graph<Multitree, Node, ()> = Graph::new();
    this.add_node(Node::new(1, "self-1"));
    this.add_node(Node::new(2, "self-2"));
    this.link(1, 2).unwrap();

    let mut other: Graph<Multitree, Node, ()> = Graph::new();
    other.add_node(Node::new(1, "other-1"));
    other.add_node(Node::new(2, "other-2"));
    other.add_node(Node::new(3, "other-3"));
    other.link(1, 3).unwrap();

    this.meld(&other).unwrap();

    assert_eq!(this.all_ids().len(), 5, "PROBE F8e: 5 nœuds attendus");
    assert_eq!(this.get(4).unwrap().name, "other-1", "PROBE F8e: other-1→4");
    assert_eq!(this.get(5).unwrap().name, "other-2", "PROBE F8e: other-2→5");
    assert_eq!(
        this.get(3).unwrap().name,
        "other-3",
        "PROBE F8e: other-3 garde 3"
    );
    assert!(this.check_invariants().is_empty(), "PROBE F8e: invariants");
}

/// F8f — `duplicate_subtree` avec id négatif présent.
/// Post-fix : `Ok`, ids frais 3 et 4 (max Ix = 2), copie fidèle.
/// Pré-fix : **panic** « attempt to add with overflow » en debug
/// (`usize::MAX + 1`) ; en release, ids frais 0/1 en collision avec les ids
/// existants → perte silencieuse.
#[test]
fn probe_f8f_duplicate_subtree_negative_id() {
    let mut g: Graph<Multitree, Node, ()> = Graph::new();
    g.add_node(Node::new(-1, "root"));
    g.add_node(Node::new(1, "a"));
    g.add_node(Node::new(2, "b"));
    g.link(-1, 1).unwrap();
    g.link(1, 2).unwrap();

    let copy_root = g.duplicate_subtree(1, -1).unwrap();

    assert_eq!(
        copy_root, 3,
        "PROBE F8f: copy_root devrait être 3 (max 2 + 1)"
    );
    assert_eq!(g.all_ids().len(), 5, "PROBE F8f: 5 nœuds attendus");
    assert_eq!(g.get(3).unwrap().name, "a", "PROBE F8f: copie de a");
    assert_eq!(g.get(4).unwrap().name, "b", "PROBE F8f: copie de b");
    assert_eq!(
        g.get(3).unwrap().children().to_vec(),
        vec![4],
        "PROBE F8f: lien interne de la copie préservé"
    );
    assert!(
        g.get(-1).unwrap().children().contains(&3),
        "PROBE F8f: graft -1→3"
    );
    assert!(g.check_invariants().is_empty(), "PROBE F8f: invariants");
}

/// F8g — `duplicate_subtree` avec `max_id == i64::MAX` dans le graphe.
/// Post-fix : `IdSpaceExhausted`, graphe inchangé.
/// Pré-fix : les 2 membres sont mappés sur le même id `i64::MAX` →
/// `SelfLoop` (ou perte silencieuse sans lien interne).
#[test]
fn probe_f8g_duplicate_subtree_exhausted() {
    let mut g: Graph<Multitree, Node, ()> = Graph::new();
    g.add_node(Node::new(0, "p"));
    g.add_node(Node::new(1, "a"));
    g.add_node(Node::new(i64::MAX, "b"));
    g.link(0, 1).unwrap();
    g.link(1, i64::MAX).unwrap();

    let err = g.duplicate_subtree(1, 0).unwrap_err();
    assert!(
        matches!(err, LinkError::IdSpaceExhausted { max_id } if max_id == i64::MAX),
        "PROBE F8g: IdSpaceExhausted{{max_id: i64::MAX}} attendu, obtenu {err:?}"
    );
    assert_eq!(g.all_ids().len(), 3, "PROBE F8g: graphe modifié sur erreur");
    assert_eq!(
        names_of(&g),
        vec!["a", "b", "p"],
        "PROBE F8g: payload modifié sur erreur"
    );
}

/// F8i — `meld` avec liens des deux côtés sur ids négatifs.
/// Post-fix : `Ok`, 4 nœuds, liens remappés via id_map (-2→-1 conservé,
/// 0→1 pour la copie de other).
/// Pré-fix : `Err(SelfLoop)` — les 2 conflits reçoivent le même id frais
/// `i64::MAX` et le lien de other est remappé sur lui-même.
#[test]
fn probe_f8i_meld_negative_ids_with_links() {
    let mut this: Graph<Multitree, Node, ()> = Graph::new();
    this.add_node(Node::new(-2, "self-minus2"));
    this.add_node(Node::new(-1, "self-minus1"));
    this.link(-2, -1).unwrap();

    let mut other: Graph<Multitree, Node, ()> = Graph::new();
    other.add_node(Node::new(-2, "other-minus2"));
    other.add_node(Node::new(-1, "other-minus1"));
    other.link(-2, -1).unwrap();

    this.meld(&other).unwrap();

    assert_eq!(this.all_ids().len(), 4, "PROBE F8i: 4 nœuds attendus");
    assert_eq!(
        this.get(-2).unwrap().children().to_vec(),
        vec![-1],
        "PROBE F8i: lien self -2→-1 conservé"
    );
    assert_eq!(
        this.get(0).unwrap().children().to_vec(),
        vec![1],
        "PROBE F8i: lien de other remappé 0→1"
    );
    assert!(this.check_invariants().is_empty(), "PROBE F8i: invariants");
}
