//! Phase-0 probes — MR-3 « génération aléatoire fail-closed » (backlog note
//! 119, finding F6 ; preuve initiale capturée par le reviewer du lot 1 dans
//! `~/.cache/mirt-batch/runs/review-random/PROBE-EVIDENCE.md`).
//!
//! Deux défauts sur entrées invalides, atteignables via l'API publique :
//!
//! - **F6a/F6b — `n` au-delà de l'espace d'adressage de l'index** : les ids
//!   générés sont `1..=n` via `Ix::from_usize`, qui **sature** à `Ix::MAX`.
//!   Au-delà, les nœuds se collapsent silencieusement sur le même id
//!   (`add_node` remplace sans erreur via `HashMap::insert`) et la double
//!   boucle de génération est en **O(n²)** avec validation de lien à chaque
//!   tentative → **hang effectif** (70 000² ≈ 2,45 milliards d'itérations ;
//!   observé à 97,6 % CPU pendant ≥ 8 min par le reviewer).
//! - **F6d/F6e — `p` invalide** : `rng.f64() < p` avec `p = NaN` est toujours
//!   faux → graphe **sans arêtes retourné silencieusement** ; `p ≤ 0` idem ;
//!   `p ≥ 1` (ou +inf) → toutes les paires tentées, résultat déterministe qui
//!   n'a plus rien d'aléatoire. Aucune validation n'existe aujourd'hui.
//!
//! Phase 0 record : écrites contre le code NON corrigé (master `1bd541a`) —
//! les probes F6a/F6b/F6d/F6e ci-dessous ÉCHOUENT (hang détecté par watchdog
//! 5 s / acceptation silencieuse) ; le fix de cette même MR (variantes
//! `try_random_*` fail-closed + wrappers infaillibles à panic lisible) les
//! rend vertes. La probe de préservation F6f passe avant ET après.
//!
//! Note sécurité des probes : les probes watchdog pré-fix laissent un thread
//! qui tourne jusqu'à la fin du binaire de test (pas de kill de thread en
//! Rust) — d'où des invocations courtes ; les cas `u16` bornent la mémoire
//! (ids saturés → ≤ 65 536 nœuds). Le cas `i64` avec `n` énorme n'est PAS
//! sondé pré-fix (ids distincts jusqu'à `i64::MAX` → croissance mémoire
//! non bornée) : il est couvert post-fix par une probe `try_*` qui retourne
//! `Err` avant toute génération.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;
use std::time::Duration;

use mirt_core::random::{random_dag, random_multitree};

fn panic_message(payload: Box<dyn Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "<non-string panic payload>".to_owned()
    }
}

/// Le message fail-fast doit pointer vers les variantes `try_`.
const FAIL_FAST_HINT: &str = "try_random_";

/// F6a — `random_multitree::<u16>(70_000, …)` : `n` > 65 535 (max u16) →
/// ids saturés/dupliqués + O(n²) → hang. Watchdog 5 s : pré-fix, timeout →
/// probe rouge ; post-fix, panic fail-fast immédiat et lisible.
#[test]
fn probe_f6a_random_multitree_n_beyond_index_space_terminates_loudly() {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let r = catch_unwind(AssertUnwindSafe(|| {
            random_multitree::<u16>(70_000, 0.5, 42)
        }));
        let _ = tx.send(r);
    });
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(g)) => panic!(
            "PROBE F6a: n=70000 en u16 devrait être refusé bruyamment, obtenu un graphe silencieux de {} nœuds / {} arêtes (ids collapsés)",
            g.all_ids().len(),
            g.weights().len()
        ),
        Ok(Err(e)) => {
            let msg = panic_message(e);
            assert!(
                msg.contains(FAIL_FAST_HINT),
                "PROBE F6a: panic sans message lisible pointant vers try_random_* : {msg}"
            );
        }
        Err(_) => panic!(
            "PROBE F6a: HANG détecté — random_multitree::<u16>(70000, 0.5, 42) n'a pas terminé en 5 s (O(n²) + ids saturés)"
        ),
    }
}

/// F6b — même classe de bug sur `random_dag` (même `from_usize` saturant,
/// même double boucle O(n²) ; sous `Dag`, `link` réussit toujours pour
/// i < j → arêtes qui s'accumulent).
#[test]
fn probe_f6b_random_dag_n_beyond_index_space_terminates_loudly() {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let r = catch_unwind(AssertUnwindSafe(|| random_dag::<u16>(70_000, 0.5, 42)));
        let _ = tx.send(r);
    });
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(g)) => panic!(
            "PROBE F6b: n=70000 en u16 devrait être refusé bruyamment, obtenu un graphe silencieux de {} nœuds / {} arêtes",
            g.all_ids().len(),
            g.weights().len()
        ),
        Ok(Err(e)) => {
            let msg = panic_message(e);
            assert!(
                msg.contains(FAIL_FAST_HINT),
                "PROBE F6b: panic sans message lisible pointant vers try_random_* : {msg}"
            );
        }
        Err(_) => panic!(
            "PROBE F6b: HANG détecté — random_dag::<u16>(70000, 0.5, 42) n'a pas terminé en 5 s"
        ),
    }
}

/// F6d — probabilités invalides sur `random_multitree` : aucune ne doit être
/// acceptée silencieusement. Pré-fix, toutes retournent un graphe (NaN/≤0 →
/// 0 arête ; ≥1/+inf → toutes les paires tentées) ; post-fix, chacune panique
/// avec un message lisible. Les échecs sont collectés pour un record phase-0
/// complet.
#[test]
fn probe_f6d_random_multitree_invalid_probabilities_rejected_loudly() {
    let invalid = [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -0.5,
        0.0,
        1.0,
        2.0,
    ];
    let mut silent: Vec<(f64, usize)> = Vec::new();
    for p in invalid {
        match catch_unwind(AssertUnwindSafe(|| random_multitree::<i64>(8, p, 42))) {
            Ok(g) => silent.push((p, g.weights().len())),
            Err(e) => {
                let msg = panic_message(e);
                assert!(
                    msg.contains(FAIL_FAST_HINT),
                    "PROBE F6d: p={p}: panic sans message lisible : {msg}"
                );
            }
        }
    }
    assert!(
        silent.is_empty(),
        "PROBE F6d: probabilités invalides acceptées silencieusement (p, arêtes) : {silent:?}"
    );
}

/// F6e — mêmes probabilités invalides sur `random_dag`.
#[test]
fn probe_f6e_random_dag_invalid_probabilities_rejected_loudly() {
    let invalid = [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -0.5,
        0.0,
        1.0,
        2.0,
    ];
    let mut silent: Vec<(f64, usize)> = Vec::new();
    for p in invalid {
        match catch_unwind(AssertUnwindSafe(|| random_dag::<i64>(8, p, 42))) {
            Ok(g) => silent.push((p, g.weights().len())),
            Err(e) => {
                let msg = panic_message(e);
                assert!(
                    msg.contains(FAIL_FAST_HINT),
                    "PROBE F6e: p={p}: panic sans message lisible : {msg}"
                );
            }
        }
    }
    assert!(
        silent.is_empty(),
        "PROBE F6e: probabilités invalides acceptées silencieusement (p, arêtes) : {silent:?}"
    );
}

/// F6f — préservations : paramètres valides inchangés (déterminisme, nombre
/// de nœuds, acyclicité du DAG). Vert pré- ET post-fix.
#[test]
fn probe_f6f_valid_params_preserved() {
    let a = random_multitree::<i64>(30, 0.15, 42);
    let b = random_multitree::<i64>(30, 0.15, 42);
    assert_eq!(
        a.canonical_hash(),
        b.canonical_hash(),
        "PROBE F6f: déterminisme de random_multitree cassé"
    );
    assert_eq!(a.all_ids().len(), 30, "PROBE F6f: nombre de nœuds modifié");

    let d = random_dag::<i64>(30, 0.15, 42);
    let d2 = random_dag::<i64>(30, 0.15, 42);
    assert_eq!(
        d.canonical_hash(),
        d2.canonical_hash(),
        "PROBE F6f: déterminisme de random_dag cassé"
    );
    assert!(
        !d.has_back_edge(),
        "PROBE F6f: random_dag a produit un cycle"
    );
}

// ---------------------------------------------------------------------------
// API ajoutée par le fix (variantes try_* fail-closed + RandomGenError) :
// ces probes ne compilent pas sur le code non corrigé.
// ---------------------------------------------------------------------------

use mirt_core::random::{RandomGenError, try_random_dag, try_random_multitree};

/// Les variantes try_* refusent `n` au-delà de l'espace d'adressage avec le
/// witness exact, AVANT toute génération (retour immédiat — pré-fix ces
/// appels hangaient dans la boucle O(n²)).
#[test]
fn probe_try_variants_refuse_n_beyond_index_space_with_witness() {
    assert!(matches!(
        try_random_multitree::<u16>(70_000, 0.5, 42),
        Err(RandomGenError::NodeCountExceedsIndexSpace {
            n: 70_000,
            max_id: 65_535
        })
    ));
    assert!(matches!(
        try_random_multitree::<u16>(65_536, 0.5, 42),
        Err(RandomGenError::NodeCountExceedsIndexSpace {
            n: 65_536,
            max_id: 65_535
        })
    ));
    assert!(matches!(
        try_random_dag::<u16>(70_000, 0.5, 42),
        Err(RandomGenError::NodeCountExceedsIndexSpace {
            n: 70_000,
            max_id: 65_535
        })
    ));
    // i64 : n au-delà de i64::MAX (from_usize sature) — retour immédiat.
    // Pré-fix ce cas n'est PAS sondé en watchdog : les ids distincts
    // jusqu'à i64::MAX feraient croître la mémoire sans borne (OOM non
    // catchable) ; ici la validation court-circuite avant toute génération.
    #[cfg(target_pointer_width = "64")]
    {
        let n = (i64::MAX as usize) + 1;
        match try_random_multitree::<i64>(n, 0.5, 42) {
            Err(RandomGenError::NodeCountExceedsIndexSpace { n: m, max_id }) => {
                assert_eq!(m, n);
                assert_eq!(max_id, i64::MAX as usize);
            }
            _ => panic!("PROBE: attendu NodeCountExceedsIndexSpace pour n=2^63 en i64"),
        }
        match try_random_dag::<i64>(n, 0.5, 42) {
            Err(RandomGenError::NodeCountExceedsIndexSpace { .. }) => {}
            _ => panic!("PROBE: attendu NodeCountExceedsIndexSpace pour random_dag n=2^63"),
        }
    }
}

/// Les variantes try_* refusent toutes les probabilités invalides (NaN,
/// ±inf, ≤ 0, ≥ 1) — matches! partout car NaN != NaN.
#[test]
fn probe_try_variants_refuse_invalid_probabilities() {
    for p in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -0.5,
        0.0,
        1.0,
        2.0,
    ] {
        assert!(
            matches!(
                try_random_multitree::<i64>(8, p, 42),
                Err(RandomGenError::InvalidProbability { .. })
            ),
            "PROBE: try_random_multitree devrait refuser p={p}"
        );
        assert!(
            matches!(
                try_random_dag::<i64>(8, p, 42),
                Err(RandomGenError::InvalidProbability { .. })
            ),
            "PROBE: try_random_dag devrait refuser p={p}"
        );
    }
}

/// Préservation : try_* et wrappers infaillibles produisent le même graphe
/// sur paramètres valides (même seed → même canonical_hash, boucle de
/// raffinement bornée donc sûre même sous `unchecked`), et n=0 donne un
/// graphe vide valide.
#[test]
fn probe_try_variants_match_wrappers_on_valid_params() {
    let t = try_random_multitree::<i64>(30, 0.15, 42).unwrap();
    let w = random_multitree::<i64>(30, 0.15, 42);
    assert_eq!(t.canonical_hash(), w.canonical_hash());
    assert_eq!(t.all_ids().len(), 30);

    let td = try_random_dag::<i64>(30, 0.15, 42).unwrap();
    let wd = random_dag::<i64>(30, 0.15, 42);
    assert_eq!(td.canonical_hash(), wd.canonical_hash());

    let empty = try_random_multitree::<i64>(0, 0.5, 42).unwrap();
    assert!(empty.all_ids().is_empty());
    let empty_d = try_random_dag::<i64>(0, 0.5, 42).unwrap();
    assert!(empty_d.all_ids().is_empty());
}
