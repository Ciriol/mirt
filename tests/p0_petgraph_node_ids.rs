//! Phase-0 probes — F5 (backlog note 119) : ids de nœuds non représentables
//! comme index de nœud petgraph (`usize`).
//!
//! Un id signé négatif **wrappe** à l'élargissement (`-5i64 as usize` est
//! énorme) : `NodeIndexable::node_bound()` renvoie alors une borne énorme et
//! `to_index()` un index énormé — les algorithmes petgraph **indexés par
//! nœud** paniquent au fond de petgraph avec une erreur d'allocation/bounds
//! opaque (« capacity overflow », …), atteignable via l'API publique
//! (`add_node(Node::new(-5, …))` puis `petgraph::algo::tarjan_scc(&g)`).
//!
//! Écrites contre le code NON corrigé d'abord (pattern phase-0 du projet) :
//! sur le code de base de MR-2 (`af609fd`) les probes fail-fast ci-dessous
//! ÉCHOUENT (panic opaque / valeurs wrappées silencieuses) ; le fix de cette
//! même MR (validateur public `Graph::check_petgraph_node_ids` + fail-fast
//! dans `node_bound`/`to_index`, arbitrage « validateur + fail-fast ») les
//! rend vertes. Les probes de préservation passent avant ET après.

#![cfg(feature = "petgraph-compat")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};

use mirt_core::model::{Graph, Node};
use petgraph::visit::NodeIndexable;

/// Exécute `f`, renvoie son résultat ou le message de panic le cas échéant.
fn catch_message<R>(f: impl FnOnce() -> R) -> Result<R, String> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(r) => Ok(r),
        Err(payload) => Err(panic_message(payload)),
    }
}

fn panic_message(payload: Box<dyn Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "<non-string panic payload>".to_owned()
    }
}

/// Graphe dont les ids incluent `-5` : valide pour mirt (clés de HashMap),
/// non représentable comme index de nœud petgraph.
fn graph_with_negative_id() -> Graph {
    let mut g: Graph = Graph::new();
    g.add_node(Node::new(-5, "neg"));
    g.add_node(Node::new(1, "one"));
    g.link(-5, 1).unwrap();
    g
}

/// Le message fail-fast doit pointer vers le validateur public.
const FAIL_FAST_HINT: &str = "check_petgraph_node_ids";

/// `tarjan_scc` alloue par `node_bound()` puis indexe par `to_index()` :
/// pre-fix, panic opaque « capacity overflow » au fond de petgraph ;
/// post-fix, panic immédiat et lisible dans l'impl mirt de `NodeIndexable`.
#[test]
fn probe_tarjan_scc_fails_fast_with_readable_message() {
    let g = graph_with_negative_id();
    let err = catch_message(|| petgraph::algo::tarjan_scc(&g)).unwrap_err();
    assert!(
        err.contains(FAIL_FAST_HINT),
        "PROBE F5: attendu un fail-fast immédiat pointant vers le validateur, obtenu : {err}"
    );
}

/// `is_cyclic_undirected` alloue `UnionFind::new(node_bound())` : même
/// contrat que ci-dessus.
#[test]
fn probe_is_cyclic_undirected_fails_fast_with_readable_message() {
    let g = graph_with_negative_id();
    let err = catch_message(|| petgraph::algo::is_cyclic_undirected(&g)).unwrap_err();
    assert!(
        err.contains(FAIL_FAST_HINT),
        "PROBE F5: attendu un fail-fast immédiat pointant vers le validateur, obtenu : {err}"
    );
}

/// Pre-fix, `node_bound()`/`to_index(-5)` renvoient silencieusement des
/// valeurs wrappées (énormes) au lieu de signaler le contrat violé.
#[test]
fn probe_node_bound_and_to_index_fail_fast_instead_of_wrapping() {
    let g = graph_with_negative_id();
    let err = catch_message(|| g.node_bound()).unwrap_err();
    assert!(
        err.contains(FAIL_FAST_HINT),
        "PROBE F5 node_bound: attendu un fail-fast lisible, obtenu : {err}"
    );
    let err = catch_message(|| g.to_index(-5)).unwrap_err();
    assert!(
        err.contains(FAIL_FAST_HINT),
        "PROBE F5 to_index: attendu un fail-fast lisible, obtenu : {err}"
    );
}

/// Préservation : les algorithmes qui n'appellent **jamais**
/// `node_bound`/`to_index` (leurs maps sont clé par `NodeId`) continuent de
/// fonctionner sur un graphe à ids négatifs, avant ET après le fix — le
/// fail-fast ne tire que sur le contrat « indexé par nœud ».
#[test]
fn probe_non_indexed_algos_keep_working_on_negative_ids() {
    let g = graph_with_negative_id();
    assert_eq!(petgraph::algo::kosaraju_scc(&g).len(), 2);
    assert!(petgraph::algo::has_path_connecting(&g, -5, 1, None));
    assert!(!petgraph::algo::has_path_connecting(&g, 1, -5, None));
    let order = petgraph::algo::toposort(&g, None).unwrap();
    assert_eq!(order.len(), 2);
    let pos: std::collections::HashMap<i64, usize> =
        order.iter().enumerate().map(|(i, &n)| (n, i)).collect();
    assert!(pos[&-5] < pos[&1], "toposort doit placer -5 avant 1");
}

// ---------------------------------------------------------------------------
// API ajoutée par le fix (validateur public + câblage des conversions) :
// ces probes ne compilent pas sur le code non corrigé.
// ---------------------------------------------------------------------------

use mirt_core::constraints::{Dag, Multitree};
use mirt_core::{
    ConversionError, MirtConversion, PetgraphConversion, PetgraphNodeIdError, Projection,
    from_petgraph, project_petgraph, to_petgraph,
};

/// Le validateur public rejette les ids négatifs avec un witness déterministe
/// (premier id fautif en ordre croissant).
#[test]
fn probe_validator_rejects_negative_ids_with_deterministic_witness() {
    let g = graph_with_negative_id();
    assert_eq!(
        g.check_petgraph_node_ids(),
        Err(PetgraphNodeIdError::UnrepresentableId { id: -5 })
    );
    let mut g2: Graph = Graph::new();
    g2.add_node(Node::new(-7, "a"));
    g2.add_node(Node::new(-5, "b"));
    assert_eq!(
        g2.check_petgraph_node_ids(),
        Err(PetgraphNodeIdError::UnrepresentableId { id: -7 })
    );
}

/// Le validateur accepte les ids représentables, y compris avec des trous
/// (non compacts) et en type non signé — aucun changement de comportement
/// pour les utilisateurs d'ids `u32`/`u64`.
#[test]
fn probe_validator_accepts_representable_ids_holes_and_unsigned() {
    let mut g: Graph = Graph::new();
    g.add_node(Node::new(1, "a"));
    g.add_node(Node::new(3, "b")); // trou : représentable, non compact
    g.link(1, 3).unwrap();
    assert_eq!(g.check_petgraph_node_ids(), Ok(()));

    let mut u: Graph<Multitree, Node<u32>, (), u32> = Graph::new();
    u.add_node(Node::new(7u32, "seven"));
    u.add_node(Node::new(u32::MAX, "max"));
    assert_eq!(u.check_petgraph_node_ids(), Ok(()));
}

/// `u64::MAX` est représentable (round-trip identité en 64 bits) mais
/// `max_id + 1` déborde `usize` : `node_bound` doit paniquer avec un message
/// lisible au lieu de saturer silencieusement.
#[cfg(target_pointer_width = "64")]
#[test]
fn probe_node_bound_overflow_panics_with_readable_message() {
    let mut g: Graph<Multitree, Node<u64>, (), u64> = Graph::new();
    g.add_node(Node::new(u64::MAX, "max"));
    let err = catch_message(|| g.node_bound()).unwrap_err();
    assert!(
        err.contains("node_bound overflow"),
        "PROBE F5: attendu un panic « node_bound overflow », obtenu : {err}"
    );
}

/// Câblage fail-closed : `from_petgraph` rejette un payload dont l'id n'est
/// pas représentable comme index de nœud petgraph.
#[test]
fn probe_from_petgraph_rejects_unrepresentable_payload_ids() {
    let mut pg = petgraph::Graph::new();
    let a = pg.add_node(Node::new(-5, "neg"));
    let b = pg.add_node(Node::new(1, "one"));
    pg.add_edge(a, b, ());
    let result: MirtConversion<Dag, Node, (), i64> = from_petgraph(&pg);
    let err = match result {
        Err(e) => e,
        Ok(_) => panic!("PROBE F5: from_petgraph doit échouer sur l'id -5"),
    };
    assert!(
        matches!(
            err,
            ConversionError::PetgraphNodeId(PetgraphNodeIdError::UnrepresentableId { id: -5 })
        ),
        "PROBE F5: variante d'erreur inattendue"
    );
}

/// `project_petgraph` ne vérifie que les nœuds **gardés** : une projection
/// excluant le nœud à id -5 réussit, celle qui le garde est rejetée.
#[test]
fn probe_project_petgraph_checks_only_kept_nodes() {
    let mut pg = petgraph::Graph::new();
    let a = pg.add_node(Node::new(-5, "neg"));
    let b = pg.add_node(Node::new(1, "one"));
    pg.add_edge(a, b, ());

    let ok: Result<Projection<Dag, Node, (), i64>, ConversionError> = project_petgraph(&pg, &[b]);
    let proj = ok.unwrap();
    assert_eq!(proj.graph.nodes().len(), 1);
    assert_eq!(proj.boundary_edges.len(), 1);

    let ko: Result<Projection<Dag, Node, (), i64>, ConversionError> =
        project_petgraph(&pg, &[a, b]);
    assert!(matches!(ko, Err(ConversionError::PetgraphNodeId(_))));
}

/// Préservation : `to_petgraph` remappe vers des indices petgraph denses —
/// immunisé par construction, aucun rejet ajouté dans ce sens (documenté
/// dans sa doc).
#[test]
fn probe_to_petgraph_still_converts_negative_ids() {
    let g = graph_with_negative_id();
    let result: PetgraphConversion<Node, (), i64> = to_petgraph(&g);
    let (pg, map) = result.unwrap();
    assert_eq!(pg.node_count(), 2);
    assert_eq!(pg.edge_count(), 1);
    // Insertion en ordre croissant d'id mirt : -5 → index 0, 1 → index 1.
    assert_eq!(map.petgraph_index(-5).map(|i| i.index()), Some(0));
    assert_eq!(map.petgraph_index(1).map(|i| i.index()), Some(1));
    assert_eq!(map.mirt_id(map.petgraph_index(-5).unwrap()), Some(-5));
}
