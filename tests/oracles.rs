//! Tests à oracles mathématiques indépendants et fixtures asymétriques.
//!
//! Philosophie : chaque test calcule la valeur attendue par un chemin de
//! code **indépendant** de l'implémentation testée (algorithme différent,
//! parcours différent, ou calcul manuel depuis la sémantique de la fixture).
//! Les fixtures **asymétriques** (degré entrant ≠ degré sortant, gauche ≠
//! droite) détectent les bugs de confusion de direction que les fixtures
//! symétriques ne peuvent pas voir — exemple historique : le bug
//! `in_degree_entropy` (MR #139) qui calculait l'entropie **sortante** et
//! était invisible sur les fixtures étoile/chaîne où les deux histogrammes
//! coïncident.
//!
//! Ces tests complètent les tests de « préservation » (qui figent le
//! comportement courant, juste ou faux) par des tests qui vérifient la
//! **correction mathématique** : si l'implémentation dérive, l'oracle
//! indépendant diverge et le test échoue.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{HashMap, HashSet, VecDeque};

use mirt_core::constraints::{Constraints, Dag};
use mirt_core::model::{ConstraintClass, Graph, Node, NodeData};
use mirt_core::random::{random_dag, random_multitree};

// ─── Helpers : constructions de graphes ────────────────────────────────────

/// DAG non pondéré depuis une liste d'arêtes.
fn dag(edges: &[(i64, i64)], n: i64) -> Graph<Dag, Node, (), i64> {
    let mut g: Graph<Dag, Node, (), i64> = Graph::new();
    for id in 1..=n {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    for &(a, b) in edges {
        g.link(a, b).expect("valid dag link");
    }
    g
}

/// DAG pondéré depuis une liste d'arêtes (origin, dest, poids).
fn weighted_dag(edges: &[(i64, i64, f64)], n: i64) -> Graph<Dag, Node, f64, i64> {
    let mut g: Graph<Dag, Node, f64, i64> = Graph::new();
    for id in 1..=n {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    for &(a, b, w) in edges {
        g.link_weighted(a, b, w).expect("valid weighted dag link");
    }
    g
}

/// DAG pondéré aléatoire : structure tirée par `random_dag`, poids pseudo-
/// aléatoires déterministes par LCG (asymétriques : chaque arête a son propre
/// poids, pas de symétrie gauche/droite).
fn random_weighted_dag(n: usize, p: f64, seed: u64) -> Graph<Dag, Node, f64, i64> {
    let base = random_dag::<i64>(n, p, seed);
    let mut g: Graph<Dag, Node, f64, i64> = Graph::new();
    for &id in &base.all_ids() {
        g.add_node(Node::new(id, format!("n{id}")));
    }
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut next_weight = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        // poids dans ]0, 10], jamais symétrique
        ((state >> 33) % 1000) as f64 / 100.0 + 0.01
    };
    for &id in &base.all_ids() {
        let children: Vec<i64> = base.children(id).to_vec();
        for c in children {
            let w = next_weight();
            g.link_weighted(id, c, w).expect("valid weighted link");
        }
    }
    g
}

/// BFS de atteignabilité indépendant (parcours en largeur explicite, ne
/// réutilise aucun helper de la bibliothèque).
fn bfs_reachable(g: &Graph<Dag, Node, (), i64>, from: i64, to: i64) -> bool {
    if from == to {
        return true;
    }
    let mut seen = HashSet::from([from]);
    let mut queue = VecDeque::from([from]);
    while let Some(cur) = queue.pop_front() {
        if g.get(cur).is_none() {
            continue;
        };
        for &c in g.children(cur) {
            if c == to {
                return true;
            }
            if seen.insert(c) {
                queue.push_back(c);
            }
        }
    }
    false
}

/// DFS itératif de atteignabilité indépendant (pile explicite, ordre différent
/// du BFS interne — détecte les bugs spécifiques au parcours).
fn dfs_reachable(g: &Graph<Dag, Node, (), i64>, from: i64, to: i64) -> bool {
    if from == to {
        return true;
    }
    let mut seen = HashSet::from([from]);
    let mut stack = vec![from];
    while let Some(cur) = stack.pop() {
        if g.get(cur).is_none() {
            continue;
        };
        for &c in g.children(cur) {
            if c == to {
                return true;
            }
            if seen.insert(c) {
                stack.push(c);
            }
        }
    }
    false
}

/// Énumère tous les chemins dirigés de `from` à `to` par DFS (oracle exponentiel,
/// réservé aux petits graphes). Chaque chemin est une liste de nœuds.
fn enumerate_paths(g: &Graph<Dag, Node, (), i64>, from: i64, to: i64) -> Vec<Vec<i64>> {
    let mut paths = Vec::new();
    let mut stack: Vec<(i64, Vec<i64>)> = vec![(from, vec![from])];
    while let Some((cur, path)) = stack.pop() {
        if cur == to {
            paths.push(path);
            continue;
        }
        if g.get(cur).is_none() {
            continue;
        };
        for &c in g.children(cur) {
            if path.contains(&c) {
                continue; // garde-fou cycle (DAG valide : jamais pris)
            }
            let mut p = path.clone();
            p.push(c);
            stack.push((c, p));
        }
    }
    paths
}

// ─── 1. transitive_reduction : oracle par suppression d'arête ───────────────

/// Oracle indépendant : une arête (u,v) appartient à la réduction transitive
/// ssi v n'est **plus** atteignable depuis u lorsque l'arête (u,v) est
/// retirée du graphe. On construit une copie du graphe sans cette arête et on
/// teste l'atteignabilité par BFS — chemin de code totalement différent de
/// `edge_is_redundant` (qui vérifie si un *autre* enfant de u atteint v).
#[test]
fn transitive_reduction_matches_edge_removal_oracle_on_random_dags() {
    for seed in 1..=10u64 {
        let g = random_dag::<i64>(8, 0.3, seed);
        let tr = g.transitive_reduction();
        let ids = g.all_ids();

        for &u in &ids {
            if g.get(u).is_none() {
                continue;
            };
            for &v in g.children(u) {
                if !ids.contains(&v) {
                    continue;
                }
                // Oracle : construire le graphe sans l'arête (u,v) et tester
                // si v reste atteignable depuis u.
                let mut without: Graph<Dag, Node, (), i64> = Graph::new();
                for &id in &ids {
                    without.add_node(Node::new(id, format!("n{id}")));
                }
                for &a in &ids {
                    if g.get(a).is_none() {
                        continue;
                    };
                    for &b in g.children(a) {
                        if ids.contains(&b) && !(a == u && b == v) {
                            let _ = without.link(a, b);
                        }
                    }
                }
                let still_reachable = bfs_reachable(&without, u, v);
                let in_reduction = tr.has_child(u, v);
                assert_eq!(
                    in_reduction, !still_reachable,
                    "seed {seed} edge {u}->{v}: in_reduction={in_reduction} but \
                     reachable_without_edge={still_reachable} (oracle: edge must be \
                     kept iff removing it disconnects v from u)"
                );
            }
        }
    }
}

/// Fixture asymétrique : la réduction transitive doit préserver l'atteignabilité
/// (même fermeture transitive) tout en retirant les arêtes redondantes. Graphe
/// où les degrés entrants et sortants diffèrent fortement.
#[test]
fn transitive_reduction_preserves_reachability_asymmetric_fixture() {
    // 1→2, 1→3, 1→4, 2→5, 3→5, 4→5, 2→6, 5→6, 1→5, 1→6
    // Arêtes transitives :
    //   1→5 (via 1→2→5, 1→3→5, 1→4→5)
    //   1→6 (via 1→2→6, 1→2→5→6, etc.)
    //   2→6 (via 2→5→6)
    // Arêtes essentielles : 1→2, 1→3, 1→4, 2→5, 3→5, 4→5, 5→6
    let g = dag(
        &[
            (1, 2),
            (1, 3),
            (1, 4),
            (2, 5),
            (3, 5),
            (4, 5),
            (2, 6),
            (5, 6),
            (1, 5),
            (1, 6),
        ],
        6,
    );
    let tr = g.transitive_reduction();

    // Même ensemble de nœuds
    assert_eq!(tr.all_ids().len(), g.all_ids().len());

    // Même fermeture transitive : pour toute paire (a,b), a atteint b dans g
    // ssi a atteint b dans tr.
    let ids = g.all_ids();
    for &a in &ids {
        for &b in &ids {
            if a == b {
                continue;
            }
            assert_eq!(
                bfs_reachable(&g, a, b),
                bfs_reachable(&tr, a, b),
                "reachability {}->{} changed by reduction",
                a,
                b
            );
        }
    }

    // Les arêtes transitives explicites ont été retirées
    assert!(!tr.has_child(1, 5), "1->5 is transitive (1->2->5)");
    assert!(!tr.has_child(1, 6), "1->6 is transitive (1->2->6)");
    assert!(!tr.has_child(2, 6), "2->6 is transitive (2->5->6)");
    // Les arêtes essentielles sont conservées
    assert!(tr.has_child(1, 2));
    assert!(tr.has_child(1, 3));
    assert!(tr.has_child(1, 4));
    assert!(tr.has_child(2, 5));
    assert!(tr.has_child(3, 5));
    assert!(tr.has_child(4, 5));
    assert!(tr.has_child(5, 6));
}

// ─── 2. depth / height : oracle par énumération exhaustive des chemins ──────

/// Oracle indépendant de `depth` : pour chaque nœud v, énumérer tous les
/// chemins depuis chaque racine jusqu'à v par DFS, prendre la longueur max.
/// `depth` utilise Kahn + programmation dynamique — algorithme différent.
#[test]
fn depth_matches_brute_force_longest_path_on_random_dags() {
    for seed in 1..=10u64 {
        let g = random_dag::<i64>(7, 0.3, seed);
        let ids = g.all_ids();
        let roots: Vec<i64> = ids
            .iter()
            .copied()
            .filter(|&id| g.get(id).is_some() && g.parents(id).is_empty())
            .collect();

        for &v in &ids {
            let mut expected = 0usize;
            for &r in &roots {
                for path in enumerate_paths(&g, r, v) {
                    expected = expected.max(path.len() - 1);
                }
            }
            assert_eq!(
                g.depth(v),
                expected,
                "seed {seed} node {v}: depth {} != brute-force {}",
                g.depth(v),
                expected
            );
        }
    }
}

/// Oracle indépendant de `height` : pour chaque nœud v, énumérer tous les
/// chemins depuis v vers chaque descendant, prendre la longueur max.
#[test]
fn height_matches_brute_force_longest_path_on_random_dags() {
    for seed in 1..=10u64 {
        let g = random_dag::<i64>(7, 0.3, seed);
        let ids = g.all_ids();

        for &v in &ids {
            let mut expected = 0usize;
            for &d in &ids {
                if d == v {
                    continue;
                }
                for path in enumerate_paths(&g, v, d) {
                    expected = expected.max(path.len() - 1);
                }
            }
            assert_eq!(
                g.height(v),
                expected,
                "seed {seed} node {v}: height {} != brute-force {}",
                g.height(v),
                expected
            );
        }
    }
}

/// Fixture asymétrique où depth et height divergent fortement (la chaîne la
/// plus longue depuis la racine n'est pas la chaîne la plus longue vers une
/// feuille). Détecte une inversion depth/height.
#[test]
fn depth_height_asymmetric_fixture_diverges() {
    //     1
    //    / \
    //   2   3
    //   |   | \
    //   4   5  6
    //       |
    //       7
    // depth(7) = 3 (1→3→5→7), height(1) = 3, depth(4) = 2, height(4) = 0
    // depth(2) = 1, height(2) = 1 ; depth(3) = 1, height(3) = 2
    let g = dag(&[(1, 2), (1, 3), (2, 4), (3, 5), (3, 6), (5, 7)], 7);

    // Oracle manuel : énumération des chemins
    assert_eq!(g.depth(7), 3, "1→3→5→7 est le plus long chemin vers 7");
    assert_eq!(g.height(1), 3, "1→3→5→7 est le plus long chemin depuis 1");
    assert_eq!(g.depth(4), 2);
    assert_eq!(g.height(4), 0);
    assert_eq!(g.depth(2), 1);
    assert_eq!(g.height(2), 1);
    assert_eq!(g.depth(3), 1);
    assert_eq!(g.height(3), 2, "3→5→7");
    // Asymétrie : depth(6)=2 mais height(6)=0 ; depth(7)=3 mais height(7)=0
    assert_eq!(g.depth(6), 2);
    assert_eq!(g.height(6), 0);
    assert_eq!(g.depth(7), 3);
    assert_eq!(g.height(7), 0);
}

// ─── 3. dijkstra vs Bellman-Ford : algorithmes indépendants ─────────────────

/// Oracle Bellman-Ford (relaxation itérative O(V·E), algorithme totalement
/// différent de Dijkstra) sur des DAG pondérés aléatoires à poids asymétriques.
#[test]
fn dijkstra_matches_bellman_ford_on_random_weighted_dags() {
    for seed in 1..=10u64 {
        let g = random_weighted_dag(8, 0.3, seed);
        let ids = g.all_ids();
        let cost = |a: i64, b: i64| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY);

        for &src in &ids {
            let sp = g.dijkstra(src, None, cost);

            // Bellman-Ford : initialiser dist[src]=0, autres=+inf, puis
            // relaxer toutes les arêtes (V-1) fois.
            let mut dist: HashMap<i64, f64> = ids.iter().map(|&id| (id, f64::INFINITY)).collect();
            dist.insert(src, 0.0);
            for _ in 0..ids.len().saturating_sub(1) {
                let mut changed = false;
                for &u in &ids {
                    let Some(&du) = dist.get(&u) else { continue };
                    if !du.is_finite() {
                        continue;
                    }
                    if g.get(u).is_none() {
                        continue;
                    };
                    for &v in g.children(u) {
                        let w = cost(u, v);
                        if !w.is_finite() {
                            continue;
                        }
                        let nd = du + w;
                        if nd < dist.get(&v).copied().unwrap_or(f64::INFINITY) {
                            dist.insert(v, nd);
                            changed = true;
                        }
                    }
                }
                if !changed {
                    break;
                }
            }

            for &v in &ids {
                let dijkstra_d = sp.dist.get(&v).copied().unwrap_or(f64::INFINITY);
                let bf_d = dist.get(&v).copied().unwrap_or(f64::INFINITY);
                if dijkstra_d.is_infinite() && bf_d.is_infinite() {
                    continue; // les deux s'accordent : inatteignable
                }
                assert!(
                    (dijkstra_d - bf_d).abs() < 1e-9,
                    "seed {seed} src {src} -> {v}: dijkstra {dijkstra_d} != bellman-ford {bf_d}"
                );
            }
        }
    }
}

// ─── 4. dag_longest_path : oracle par énumération exhaustive ────────────────

/// Oracle indépendant : énumérer tous les chemins depuis `start` par DFS,
/// calculer le coût de chacun, prendre le max. Compare au résultat de
/// `dag_longest_path` (relaxation en ordre topologique — algorithme différent).
#[test]
fn dag_longest_path_matches_brute_force_on_random_weighted_dags() {
    for seed in 1..=10u64 {
        let g = random_weighted_dag(7, 0.3, seed);
        let ids = g.all_ids();
        let cost = |a: i64, b: i64| g.edge_weight(a, b).copied().unwrap_or(f64::NEG_INFINITY);

        for &src in &ids {
            // Oracle : énumérer tous les chemins depuis src
            let mut best_cost = 0.0f64; // chemin trivial [src] de coût 0
            let mut stack: Vec<(i64, f64)> = vec![(src, 0.0)];
            while let Some((cur, c)) = stack.pop() {
                if c > best_cost {
                    best_cost = c;
                }
                if g.get(cur).is_none() {
                    continue;
                };
                for &v in g.children(cur) {
                    let w = cost(cur, v);
                    if w.is_finite() {
                        stack.push((v, c + w));
                    }
                }
            }

            let result = g.dag_longest_path(Some(src), cost);
            assert!(result.is_some(), "seed {seed} src {src}: expected Some");
            let (path, total) = result.unwrap();
            assert!(
                (total - best_cost).abs() < 1e-9,
                "seed {seed} src {src}: dag_longest_path total {total} != brute-force {best_cost}"
            );
            // Vérifier que le chemin retourné a bien le coût annoncé
            let mut path_cost = 0.0;
            for w in path.windows(2) {
                path_cost += cost(w[0], w[1]);
            }
            assert!(
                (path_cost - total).abs() < 1e-9,
                "seed {seed} src {src}: path cost {path_cost} != announced total {total}"
            );
            // Vérifier que le chemin est valide (chaque étape est une arête)
            for w in path.windows(2) {
                assert!(
                    g.has_child(w[0], w[1]),
                    "seed {seed} src {src}: path step {}->{} is not an edge",
                    w[0],
                    w[1]
                );
            }
        }
    }
}

/// Fixture asymétrique avec poids négatifs : le plus long chemin n'est pas le
/// plus court en nombre d'arêtes, et certains poids sont négatifs.
#[test]
fn dag_longest_path_asymmetric_negative_weights() {
    // 1→2 (5.0), 1→3 (1.0), 3→2 (1.0), 2→4 (-10.0), 3→4 (8.0)
    // Depuis 1 : chemin 1→3→4 = 1+8 = 9 ; chemin 1→2→4 = 5-10 = -5 ;
    // chemin 1→3→2→4 = 1+1-10 = -8. Max = 9 via [1,3,4].
    let g = weighted_dag(
        &[
            (1, 2, 5.0),
            (1, 3, 1.0),
            (3, 2, 1.0),
            (2, 4, -10.0),
            (3, 4, 8.0),
        ],
        4,
    );
    let cost = |a: i64, b: i64| g.edge_weight(a, b).copied().unwrap_or(f64::NEG_INFINITY);

    let (path, total) = g.dag_longest_path(Some(1), cost).unwrap();
    assert_eq!(total, 9.0, "1→3→4 = 1+8 = 9 est le max");
    assert_eq!(path, vec![1, 3, 4]);

    // Oracle indépendant : énumération
    let mut best = f64::NEG_INFINITY;
    let mut stack: Vec<(i64, f64, Vec<i64>)> = vec![(1, 0.0, vec![1])];
    while let Some((cur, c, p)) = stack.pop() {
        if c > best {
            best = c;
        }
        if g.get(cur).is_none() {
            continue;
        };
        for &v in g.children(cur) {
            let w = cost(cur, v);
            if w.is_finite() {
                let mut np = p.clone();
                np.push(v);
                stack.push((v, c + w, np));
            }
        }
    }
    assert!((best - 9.0).abs() < 1e-12, "oracle lui-même: best={best}");
}

// ─── 5. immediate_dominators : oracle par définition (suppression de nœud) ──

/// Oracle indépendant basé sur la **définition** : d domine n (depuis la racine
/// r) ssi tout chemin de r à n passe par d, c'est-à-dire si retirer d du graphe
/// rend n inatteignable depuis r. On calcule ainsi l'ensemble complet des
/// dominateurs de chaque nœud, puis on en déduit idom par la propriété :
/// idom(n) est l'unique dominateur strict de n dominé par tous les autres.
#[test]
fn immediate_dominators_matches_definition_oracle_on_random_dags() {
    for seed in 1..=8u64 {
        let g = random_dag::<i64>(7, 0.3, seed);
        let ids = g.all_ids();
        if ids.is_empty() {
            continue;
        }

        for &root in &ids {
            let idom = g.immediate_dominators(root);

            // Pour chaque nœud n atteignable depuis root, calculer Dom(n) par
            // la définition (test de suppression).
            for &n in &ids {
                if !bfs_reachable(&g, root, n) {
                    assert!(
                        !idom.contains_key(&n),
                        "seed {seed} root {root}: unreachable node {n} should be absent"
                    );
                    continue;
                }

                // Dom(n) = {d : retirer d rend n inatteignable depuis root}
                // (inclut root et n eux-mêmes)
                let mut dom_n: HashSet<i64> = HashSet::new();
                for &d in &ids {
                    if d == n {
                        dom_n.insert(d);
                        continue;
                    }
                    // Construire le graphe sans d
                    let mut without: Graph<Dag, Node, (), i64> = Graph::new();
                    for &id in &ids {
                        if id != d {
                            without.add_node(Node::new(id, format!("n{id}")));
                        }
                    }
                    for &a in &ids {
                        if a == d {
                            continue;
                        }
                        if g.get(a).is_none() {
                            continue;
                        };
                        for &b in g.children(a) {
                            if b != d && ids.contains(&b) {
                                let _ = without.link(a, b);
                            }
                        }
                    }
                    if !bfs_reachable(&without, root, n) {
                        dom_n.insert(d);
                    }
                }

                // idom(n) = l'unique d ∈ Dom(n)\{n} tel que tout autre d' ∈
                // Dom(n)\{n,d} domine d (i.e. d' ∈ Dom(d)).
                if n == root {
                    assert_eq!(idom.get(&n), Some(&root), "idom(root) == root");
                    continue;
                }
                let strict_doms: Vec<i64> = dom_n.iter().copied().filter(|&d| d != n).collect();
                assert!(
                    !strict_doms.is_empty(),
                    "seed {seed} root {root} node {n}: reachable node must have \
                     at least root as dominator"
                );

                // Calculer Dom(d) pour chaque dominateur strict candidat
                let mut dom_of: HashMap<i64, HashSet<i64>> = HashMap::new();
                for &d in &strict_doms {
                    let mut dom_d: HashSet<i64> = HashSet::new();
                    for &d2 in &ids {
                        if d2 == d {
                            dom_d.insert(d2);
                            continue;
                        }
                        let mut without: Graph<Dag, Node, (), i64> = Graph::new();
                        for &id in &ids {
                            if id != d2 {
                                without.add_node(Node::new(id, format!("n{id}")));
                            }
                        }
                        for &a in &ids {
                            if a == d2 {
                                continue;
                            }
                            if g.get(a).is_none() {
                                continue;
                            };
                            for &b in g.children(a) {
                                if b != d2 && ids.contains(&b) {
                                    let _ = without.link(a, b);
                                }
                            }
                        }
                        if !bfs_reachable(&without, root, d) {
                            dom_d.insert(d2);
                        }
                    }
                    dom_of.insert(d, dom_d);
                }

                // idom(n) = le d tel que ∀d' ∈ strict_doms\{d}, d' ∈ Dom(d)
                let mut expected_idom: Option<i64> = None;
                for &d in &strict_doms {
                    let all_others_dominate_d = strict_doms
                        .iter()
                        .filter(|&&d2| d2 != d)
                        .all(|&d2| dom_of.get(&d).is_some_and(|s| s.contains(&d2)));
                    if all_others_dominate_d {
                        assert!(
                            expected_idom.is_none(),
                            "seed {seed} root {root} node {n}: multiple idom candidates"
                        );
                        expected_idom = Some(d);
                    }
                }

                assert_eq!(
                    idom.get(&n).copied(),
                    expected_idom,
                    "seed {seed} root {root} node {n}: idom {:?} != oracle {:?}",
                    idom.get(&n),
                    expected_idom
                );
            }
        }
    }
}

/// Fixture asymétrique : diamant avec raccourci, où idom diffère de ce qu'un
/// BFS naïf donnerait.
#[test]
fn immediate_dominators_asymmetric_shortcut_fixture() {
    // 1→2, 1→3, 2→4, 3→4, 1→4 (raccourci direct)
    // Dom(4) = {1, 4} car le chemin direct 1→4 évite 2 et 3.
    // idom(4) = 1, idom(2) = 1, idom(3) = 1.
    let g = dag(&[(1, 2), (1, 3), (2, 4), (3, 4), (1, 4)], 4);
    let idom = g.immediate_dominators(1);
    assert_eq!(idom[&1], 1);
    assert_eq!(idom[&2], 1);
    assert_eq!(idom[&3], 1);
    assert_eq!(idom[&4], 1, "le raccourci 1→4 fait de 1 l'idom de 4");

    // Oracle par définition : retirer 2 ne déconnecte pas 4 de 1 (chemin 1→4
    // direct et 1→3→4) ; retirer 1 déconnecte tout.
    // Vérifier dominates() contre l'oracle
    assert!(g.dominates(1, 1, 4));
    assert!(!g.dominates(1, 2, 4), "1→3→4 et 1→4 évitent 2");
    assert!(!g.dominates(1, 3, 4), "1→2→4 et 1→4 évitent 3");
}

// ─── 6. wl_fingerprint : invariance par ordre d'insertion ───────────────────

/// Oracle : l'empreinte WL doit être invariante sous permutation de l'ordre
/// d'insertion des nœuds et des liens (même graphe abstrait → même empreinte).
/// Fixture asymétrique pour éviter les collisions triviales.
#[test]
fn wl_fingerprint_invariant_under_insertion_order() {
    let edges: [(i64, i64); 7] = [(1, 2), (1, 3), (2, 4), (2, 5), (3, 5), (4, 6), (5, 6)];

    // Construction A : nœuds et liens dans l'ordre naturel
    let mut ga: Graph<Dag, Node, (), i64> = Graph::new();
    for id in 1..=6 {
        ga.add_node(Node::new(id, format!("n{id}")));
    }
    for &(a, b) in &edges {
        ga.link(a, b).unwrap();
    }

    // Construction B : nœuds en ordre inverse, liens en ordre mélangé
    let mut gb: Graph<Dag, Node, (), i64> = Graph::new();
    for id in (1..=6).rev() {
        gb.add_node(Node::new(id, format!("n{id}")));
    }
    for &(a, b) in edges.iter().rev() {
        gb.link(a, b).unwrap();
    }

    // Construction C : ordre aléatoire déterministe
    let mut gc: Graph<Dag, Node, (), i64> = Graph::new();
    for id in [3, 1, 5, 2, 6, 4] {
        gc.add_node(Node::new(id, format!("n{id}")));
    }
    for &(a, b) in &[(3, 5), (1, 2), (5, 6), (2, 4), (1, 3), (4, 6), (2, 5)] {
        gc.link(a, b).unwrap();
    }

    assert_eq!(
        ga.wl_fingerprint(),
        gb.wl_fingerprint(),
        "hash must not depend on node/link insertion order (A vs B)"
    );
    assert_eq!(
        ga.wl_fingerprint(),
        gc.wl_fingerprint(),
        "hash must not depend on node/link insertion order (A vs C)"
    );
    assert_eq!(
        ga.wl_fingerprint_fast(),
        gb.wl_fingerprint_fast(),
        "fast hash must also be insertion-order invariant"
    );
}

/// L'empreinte WL doit **différer** pour ces graphes non isomorphes (pas de
/// collision triviale sur des fixtures asymétriques).
#[test]
fn wl_fingerprint_distinguishes_non_isomorphic_graphs() {
    // Deux graphes à 4 nœuds et 4 arêtes, non isomorphes :
    // A : 1→2, 1→3, 2→4, 3→4 (diamant)
    // B : 1→2, 2→3, 3→4, 1→4 (chaîne + raccourci)
    let a = dag(&[(1, 2), (1, 3), (2, 4), (3, 4)], 4);
    let b = dag(&[(1, 2), (2, 3), (3, 4), (1, 4)], 4);
    assert_ne!(
        a.wl_fingerprint(),
        b.wl_fingerprint(),
        "non-isomorphic graphs must have different WL fingerprints on these fixtures"
    );
}

// ─── 7. topological_generations vs depth : oracle croisé ────────────────────

/// Oracle croisé : la génération topologique d'un nœud (indice dans
/// `topological_generations()`) doit être égale à sa `depth` (plus long chemin
/// depuis une racine). Les deux sont calculés par des chemins de code
/// différents — `topological_generations` groupe par vagues de Kahn, `depth`
/// utilise la map de profondeur mutualisée.
#[test]
fn topological_generations_match_depth_on_random_dags() {
    for seed in 1..=10u64 {
        let g = random_dag::<i64>(8, 0.3, seed);
        let gens = g.topological_generations();
        let ids = g.all_ids();

        for (gen_idx, generation) in gens.iter().enumerate() {
            for &v in generation {
                assert_eq!(
                    g.depth(v),
                    gen_idx,
                    "seed {seed} node {v}: generation {gen_idx} != depth {}",
                    g.depth(v)
                );
            }
        }

        // Chaque nœud apparaît dans exactement une génération
        let mut seen: HashSet<i64> = HashSet::new();
        for generation in &gens {
            for &v in generation {
                assert!(seen.insert(v), "seed {seed} node {v} in two generations");
            }
        }
        assert_eq!(seen.len(), ids.len(), "seed {seed}: all nodes covered");
    }
}

// ─── 8. is_ancestor : oracle différentiel vs paths_between ──────────────────

/// Oracle différentiel : `is_ancestor(a,b)` (BFS early-exit) doit coïncider
/// avec `!paths_between(a,b).is_empty()` (énumération DFS exhaustive) pour
/// a≠b. Deux algorithmes de parcours différents doivent s'accorder.
#[test]
fn is_ancestor_matches_path_enumeration_on_random_dags() {
    for seed in 1..=10u64 {
        let g = random_dag::<i64>(7, 0.3, seed);
        let ids = g.all_ids();
        for &a in &ids {
            for &b in &ids {
                if a == b {
                    assert!(!g.is_ancestor(a, b), "a node is not its own ancestor");
                    continue;
                }
                let enum_says = !g.paths_between(a, b).is_empty();
                assert_eq!(
                    g.is_ancestor(a, b),
                    enum_says,
                    "seed {seed} pair {a}->{b}: is_ancestor {} != enumeration {}",
                    g.is_ancestor(a, b),
                    enum_says
                );
                // Triple vérification : DFS indépendant
                assert_eq!(
                    g.is_ancestor(a, b),
                    dfs_reachable(&g, a, b),
                    "seed {seed} pair {a}->{b}: is_ancestor != independent DFS"
                );
            }
        }
    }
}

// ─── 9. ancestor_ids / descendant_ids : oracle DFS indépendant ──────────────

/// Oracle indépendant : `descendant_ids` utilise un BFS mutualisé ; on
/// vérifie contre un DFS itératif à pile explicite (ordre de parcours
/// différent, détecte les bugs spécifiques au BFS).
#[test]
fn descendant_ancestor_ids_match_independent_dfs_on_random_dags() {
    for seed in 1..=10u64 {
        let g = random_dag::<i64>(8, 0.3, seed);
        let ids = g.all_ids();

        for &v in &ids {
            // Oracle DFS pour les descendants
            let mut dfs_desc: HashSet<i64> = HashSet::new();
            let mut stack = vec![v];
            let mut seen = HashSet::from([v]);
            while let Some(cur) = stack.pop() {
                if g.get(cur).is_none() {
                    continue;
                };
                for &c in g.children(cur) {
                    if seen.insert(c) {
                        dfs_desc.insert(c);
                        stack.push(c);
                    }
                }
            }
            let lib_desc: HashSet<i64> = g.descendant_ids(v).into_iter().collect();
            assert_eq!(
                lib_desc, dfs_desc,
                "seed {seed} node {v}: descendant_ids {:?} != DFS {:?}",
                lib_desc, dfs_desc
            );

            // Oracle DFS pour les ancêtres (parcours inversé)
            let mut dfs_anc: HashSet<i64> = HashSet::new();
            let mut stack = vec![v];
            let mut seen = HashSet::from([v]);
            while let Some(cur) = stack.pop() {
                if g.get(cur).is_none() {
                    continue;
                };
                for &p in g.parents(cur) {
                    if seen.insert(p) {
                        dfs_anc.insert(p);
                        stack.push(p);
                    }
                }
            }
            let lib_anc: HashSet<i64> = g.ancestor_ids(v).into_iter().collect();
            assert_eq!(
                lib_anc, dfs_anc,
                "seed {seed} node {v}: ancestor_ids {:?} != DFS {:?}",
                lib_anc, dfs_anc
            );
        }
    }
}

// ─── 10. out_degree_entropy : oracle asymétrique manuel ─────────────────────

/// Fixture asymétrique où les histogrammes de degrés entrants et sortants
/// **diffèrent** — un bug de confusion de direction (comme celui de la MR #139
/// sur `in_degree_entropy`) serait détecté. L'entropie de Shannon est
/// recalculée à la main depuis la sémantique de la fixture.
#[test]
fn out_degree_entropy_asymmetric_oracle() {
    // 1→2, 1→3, 1→4, 2→5
    // Degrés sortants : nœud 1: 3, nœud 2: 1, nœuds 3,4,5: 0
    //   histogramme {3:1, 1:1, 0:3}, n=5
    // Degrés entrants : nœud 1: 0, nœuds 2,3,4,5: 1
    //   histogramme {0:1, 1:4}, n=5
    // Les deux entropies sont différentes → le test distingue in de out.
    let g = dag(&[(1, 2), (1, 3), (1, 4), (2, 5)], 5);

    // Oracle out-degree : histogramme {0:3, 1:1, 3:1}
    let out_hist: HashMap<usize, usize> = [(0, 3), (1, 1), (3, 1)].into_iter().collect();
    let n = 5.0f64;
    let expected_out: f64 = -out_hist
        .values()
        .map(|&c| {
            let p = c as f64 / n;
            p * p.log2()
        })
        .sum::<f64>();

    // Oracle in-degree : histogramme {0:1, 1:4}
    let in_hist: HashMap<usize, usize> = [(0, 1), (1, 4)].into_iter().collect();
    let expected_in: f64 = -in_hist
        .values()
        .map(|&c| {
            let p = c as f64 / n;
            p * p.log2()
        })
        .sum::<f64>();

    // Les deux oracles doivent différer (sinon le test ne distingue rien)
    assert!(
        (expected_out - expected_in).abs() > 0.1,
        "fixture must be asymmetric: out H={expected_out} vs in H={expected_in}"
    );

    let h_out = g.out_degree_entropy();
    let h_in = g.in_degree_entropy();

    assert!(
        (h_out - expected_out).abs() < 1e-12,
        "out_degree_entropy {h_out} != oracle {expected_out}"
    );
    assert!(
        (h_in - expected_in).abs() < 1e-12,
        "in_degree_entropy {h_in} != oracle {expected_in}"
    );
    // Anti-régression : les deux valeurs ne doivent pas être interverties
    assert!(
        (h_out - expected_in).abs() > 0.1,
        "out_degree_entropy returned the in-degree value (direction confusion)"
    );
    assert!(
        (h_in - expected_out).abs() > 0.1,
        "in_degree_entropy returned the out-degree value (direction confusion)"
    );
}

/// Second fixture asymétrique pour `normalized_in_degree_entropy` : la
/// normalisation par log2(n) doit être appliquée à la bonne entropie.
#[test]
fn normalized_in_degree_entropy_asymmetric_oracle() {
    // Chaîne asymétrique : 1→2, 1→3, 2→4, 2→5, 3→5
    // Degrés entrants : 1:0, 2:1, 3:1, 4:1, 5:2
    //   histogramme {0:1, 1:3, 2:1}, n=5
    let g = dag(&[(1, 2), (1, 3), (2, 4), (2, 5), (3, 5)], 5);

    let in_hist: HashMap<usize, usize> = [(0, 1), (1, 3), (2, 1)].into_iter().collect();
    let n = 5.0f64;
    let expected_in: f64 = -in_hist
        .values()
        .map(|&c| {
            let p = c as f64 / n;
            p * p.log2()
        })
        .sum::<f64>();
    let expected_norm = expected_in / n.log2();

    let h = g.in_degree_entropy();
    let hn = g.normalized_in_degree_entropy();
    assert!(
        (h - expected_in).abs() < 1e-12,
        "in-degree H {h} != {expected_in}"
    );
    assert!(
        (hn - expected_norm).abs() < 1e-12,
        "normalized {hn} != {expected_norm}"
    );
}

// ─── 11. classify_constraints : oracle différentiel ─────────────────────────

/// Oracle différentiel : `classify_constraints()` doit coïncider avec les
/// vérifications indépendantes `has_back_edge()` (détection de cycle par DFS)
/// et `has_diamond()` (détection de diamant par DFS 3 couleurs). Sur des DAGs
/// valides construits par l'API, le résultat doit être Multitree ou Dag selon
/// la présence d'un diamant.
#[test]
fn classify_constraints_matches_independent_checks_on_random_dags() {
    for seed in 1..=20u64 {
        let g = random_dag::<i64>(8, 0.3, seed);
        let class = g.classify_constraints();

        // Un random_dag est acyclique par construction (i<j pour chaque arête)
        assert!(
            !g.has_back_edge(),
            "seed {seed}: random_dag must be acyclic"
        );

        let has_diamond = g.has_diamond();
        match class {
            ConstraintClass::Multitree => {
                assert!(
                    !has_diamond,
                    "seed {seed}: classified Multitree but has_diamond() = true"
                );
            }
            ConstraintClass::Dag { diamond: (a, b) } => {
                assert!(
                    has_diamond,
                    "seed {seed}: classified Dag but has_diamond() = false"
                );
                // Le témoin doit être un vrai diamant : deux chemins distincts
                assert!(
                    g.count_paths(a, b) >= 2,
                    "seed {seed}: witness ({a},{b}) is not a real diamond"
                );
            }
            ConstraintClass::Cyclic { .. } => {
                panic!("seed {seed}: random_dag classified as Cyclic");
            }
            _ => {
                panic!("seed {seed}: unexpected ConstraintClass variant");
            }
        }
    }
}

// ─── 12. count_paths : oracle par énumération sur fixtures asymétriques ─────

/// Oracle : `count_paths` (programmation dynamique en ordre topologique) doit
/// égaler le nombre de chemins énumérés par DFS exhaustive. Fixture
/// asymétrique en forme de « diamants empilés inégaux » où les nombres de
/// chemins ne sont pas des puissances de 2.
#[test]
fn count_paths_asymmetric_stacked_diamonds_oracle() {
    // Diamants empilés asymétriques :
    // 1→2, 1→3          (2 chemins vers {2,3})
    // 2→4, 3→4          (diamond → 2 chemins 1→4)
    // 2→5               (chemin supplémentaire)
    // 4→6, 5→6          (diamond → chemins 1→6 = chemins(1→4) + chemins(1→5))
    // 4→7               (feuille)
    // chemins(1→4) = 2, chemins(1→5) = 1, chemins(1→6) = 2+1 = 3
    // chemins(1→7) = 2
    let g = dag(
        &[
            (1, 2),
            (1, 3),
            (2, 4),
            (3, 4),
            (2, 5),
            (4, 6),
            (5, 6),
            (4, 7),
        ],
        7,
    );

    // Oracle par énumération DFS
    for &a in &g.all_ids() {
        for &b in &g.all_ids() {
            let enumerated = enumerate_paths(&g, a, b).len();
            assert_eq!(
                g.count_paths(a, b) as usize,
                enumerated,
                "pair {a}->{b}: count_paths {} != enumerated {}",
                g.count_paths(a, b),
                enumerated
            );
        }
    }

    // Valeurs spécifiques épinglées (calculées à la main)
    assert_eq!(g.count_paths(1, 4), 2);
    assert_eq!(g.count_paths(1, 5), 1);
    assert_eq!(g.count_paths(1, 6), 3, "2 via 4 + 1 via 5");
    assert_eq!(g.count_paths(1, 7), 2);
    assert_eq!(g.count_paths(2, 6), 2, "2→4→6 et 2→5→6");
}

// ─── 13. subgraph set operations : oracles ensemblistes ─────────────────────

/// Oracle ensembliste pour `union` : l'union de deux DAGs à ids **disjoints**
/// doit contenir exactement les nœuds et arêtes des deux operandes (union
/// ensembliste). Vérifié par un calcul indépendant des ensembles attendus.
/// Note : `union` refuse les ids en conflit (`NodeIdConflict`) — les operandes
/// doivent avoir des ensembles d'ids disjoints.
#[test]
fn union_matches_set_theoretic_oracle() {
    // Ids disjoints : g1 a {1,2,3}, g2 a {4,5,6}
    let g1 = dag(&[(1, 2), (2, 3)], 3);
    let mut g2_disjoint: Graph<Dag, Node, (), i64> = Graph::new();
    for id in [4, 5, 6] {
        g2_disjoint.add_node(Node::new(id, format!("n{id}")));
    }
    g2_disjoint.link(4, 5).unwrap();
    g2_disjoint.link(5, 6).unwrap();
    g2_disjoint.link(4, 6).unwrap();

    let u = g1.union(&g2_disjoint).expect("disjoint union");

    // Oracle : ensemble des nœuds = union des ensembles
    let expected_nodes: HashSet<i64> = [1, 2, 3, 4, 5, 6].into_iter().collect();
    let actual_nodes: HashSet<i64> = u.all_ids().into_iter().collect();
    assert_eq!(actual_nodes, expected_nodes, "union node set");

    // Oracle : ensemble des arêtes = union des ensembles d'arêtes
    let expected_edges: HashSet<(i64, i64)> = [(1, 2), (2, 3), (4, 5), (5, 6), (4, 6)]
        .into_iter()
        .collect();
    let mut actual_edges: HashSet<(i64, i64)> = HashSet::new();
    for &a in &u.all_ids() {
        if u.get(a).is_none() {
            continue;
        };
        for &b in u.children(a) {
            actual_edges.insert((a, b));
        }
    }
    assert_eq!(actual_edges, expected_edges, "union edge set");
}

/// Oracle ensembliste pour `intersection` : seuls les nœuds et arêtes communs
/// aux deux operandes sont conservés.
#[test]
fn intersection_matches_set_theoretic_oracle() {
    let g1 = dag(&[(1, 2), (2, 3), (1, 3)], 3);
    let g2 = dag(&[(1, 2), (2, 3)], 3);

    let i = g1.intersection(&g2).expect("compatible intersection");

    // Nœuds communs : {1, 2, 3}
    let expected_nodes: HashSet<i64> = [1, 2, 3].into_iter().collect();
    let actual_nodes: HashSet<i64> = i.all_ids().into_iter().collect();
    assert_eq!(actual_nodes, expected_nodes);

    // Arêtes communes : {(1,2), (2,3)} — (1,3) n'est que dans g1
    let expected_edges: HashSet<(i64, i64)> = [(1, 2), (2, 3)].into_iter().collect();
    let mut actual_edges: HashSet<(i64, i64)> = HashSet::new();
    for &a in &i.all_ids() {
        if i.get(a).is_none() {
            continue;
        };
        for &b in i.children(a) {
            actual_edges.insert((a, b));
        }
    }
    assert_eq!(actual_edges, expected_edges, "intersection edge set");
}

/// Oracle ensembliste pour `difference` : les nœuds de g1 **absents** de g2
/// (différence sur les ids de nœuds, pas sur les arêtes), et les liens de g1
/// dont les **deux extrémités survivent** (absentes de g2). Sémantique
/// networkx `difference`.
#[test]
fn difference_matches_set_theoretic_oracle() {
    // g1 a les nœuds {1,2,3,4} et les arêtes (1,2),(2,3),(3,4),(1,4)
    // g2 a les nœuds {3,4} uniquement (et une arête interne)
    // difference = nœuds {1,2} (absents de g2) + arêtes dont les deux
    // extrémités sont dans {1,2} : seule (1,2) qualifie.
    // (2,3) et (3,4) et (1,4) sont perdues car 3 et 4 ne survivent pas.
    let g1 = dag(&[(1, 2), (2, 3), (3, 4), (1, 4)], 4);
    let mut g2: Graph<Dag, Node, (), i64> = Graph::new();
    g2.add_node(Node::new(3, "n3"));
    g2.add_node(Node::new(4, "n4"));
    g2.link(3, 4).unwrap();

    let d = g1.difference(&g2).expect("compatible difference");

    // Oracle nœuds : {1,2,3,4} \ {3,4} = {1,2}
    let expected_nodes: HashSet<i64> = [1, 2].into_iter().collect();
    let actual_nodes: HashSet<i64> = d.all_ids().into_iter().collect();
    assert_eq!(actual_nodes, expected_nodes, "difference node set");

    // Oracle arêtes : seules les arêtes de g1 dont les DEUX extrémités
    // survivent (sont absentes de g2). (1,2) qualifie ; (2,3), (3,4), (1,4)
    // ont une extrémité dans {3,4} → perdues.
    let expected_edges: HashSet<(i64, i64)> = [(1, 2)].into_iter().collect();
    let mut actual_edges: HashSet<(i64, i64)> = HashSet::new();
    for &a in &d.all_ids() {
        if d.get(a).is_none() {
            continue;
        };
        for &b in d.children(a) {
            actual_edges.insert((a, b));
        }
    }
    assert_eq!(actual_edges, expected_edges, "difference edge set");
}

// ─── 15. count_paths : oracle Fibonacci (chaîne « skip ») ──────────────────

/// Fibonacci par récurrence indépendante du code testé : F(1) = F(2) = 1,
/// F(k) = F(k-1) + F(k-2).
fn fib(k: usize) -> u64 {
    if k <= 2 {
        return 1;
    }
    let (mut a, mut b) = (1u64, 1u64); // F(1), F(2)
    for _ in 3..=k {
        let c = a + b;
        a = b;
        b = c;
    }
    b
}

/// Chaîne « skip » : nœuds 1..=n+1, arêtes i→i+1 et i→i+2. Le nombre de
/// chemins 1→(n+1) suit p(n) = p(n-1) + p(n-2) avec p(0) = p(1) = 1, donc
/// p(n) = F(n+1) — oracle indépendant de l'implémentation (DP topologique
/// vs récurrence de Fibonacci écrite ici).
#[test]
fn count_paths_skip_chain_matches_fibonacci_oracle() {
    for &n in &[10usize, 20, 30] {
        let mut edges = Vec::new();
        for i in 1..=(n as i64) {
            edges.push((i, i + 1));
            if i + 2 <= n as i64 + 1 {
                edges.push((i, i + 2));
            }
        }
        let g = dag(&edges, n as i64 + 1);
        assert_eq!(
            g.count_paths(1, n as i64 + 1),
            fib(n + 1),
            "skip-chain n={n}: count_paths must equal F(n+1) (independent recurrence)"
        );
    }
    // Valeurs exactes épinglées (audit 2026-12-29, finding F3) : corrige le
    // commentaire « ~F(30) ~ 832k » de src/model.rs — F(30) = 832 040 est
    // décalé d'un indice ; la valeur exacte à n=30 est F(31) = 1 346 269.
    assert_eq!(fib(30), 832_040);
    assert_eq!(fib(31), 1_346_269);
}

// ─── 16. count_paths : oracle de saturation documentée (diamants empilés) ──

/// Chaîne de `k` diamants en série (ids 1-based) : le diamant j a pour entrée
/// e = 3j+1, deux nœuds intermédiaires e+1, e+2 et une sortie e+3. Chaque
/// diamant double le nombre de chemins : chemins(1 → 3k+1) = 2^k. Oracle :
/// valeurs exactes tant que 2^k tient dans u64, puis **saturation documentée**
/// à u64::MAX (rustdoc de `count_paths` : « Counts saturate at u64::MAX
/// rather than panicking »).
fn stacked_diamonds(k: usize) -> Graph<Dag, Node, (), i64> {
    let mut edges = Vec::new();
    for j in 0..k {
        let e = 3 * j as i64 + 1;
        edges.push((e, e + 1));
        edges.push((e, e + 2));
        edges.push((e + 1, e + 3));
        edges.push((e + 2, e + 3));
    }
    dag(&edges, 3 * k as i64 + 1)
}

#[test]
fn count_paths_stacked_diamonds_saturation_oracle() {
    // Doublement exact (oracle 2^k) tant que la valeur tient dans u64.
    assert_eq!(stacked_diamonds(10).count_paths(1, 31), 1u64 << 10);
    assert_eq!(stacked_diamonds(63).count_paths(1, 190), 1u64 << 63);
    // Saturation documentée : 2^64 déborde → u64::MAX exactement, sans panic.
    assert_eq!(stacked_diamonds(64).count_paths(1, 193), u64::MAX);
    assert_eq!(stacked_diamonds(65).count_paths(1, 196), u64::MAX);
    // Conventions documentées : count_paths(a, a) = 1 (chemin de longueur 0) ;
    // extrémité inconnue → 0.
    let g = stacked_diamonds(2);
    assert_eq!(g.count_paths(1, 1), 1);
    assert_eq!(g.count_paths(1, 999), 0);
}

// ─── 17. bornes documentées / mathématiques sur graphes aléatoires seedés ──

/// Vérifie les bornes de toutes les mesures sur un graphe de `n` nœuds :
/// chaque valeur doit être finie (pas de NaN) et dans son intervalle —
/// documenté (rustdoc) ou mathématiquement prouvable (borne rappelée en
/// commentaire). EPS absorbe l'arrondi flottant aux bornes.
fn check_bounds<C: Constraints, N: NodeData<i64>, E>(g: &Graph<C, N, E, i64>, n: usize, ctx: &str) {
    const EPS: f64 = 1e-9;
    let nf = n as f64;
    let log2n = nf.log2();
    let max_bw = ((n - 1) * (n - 2)) as f64; // paires ordonnées (s,t) hors v

    // Entropies de Shannon sur n nœuds : 0 ≤ H ≤ log2(n) (borne math).
    for (name, h) in [
        ("out_degree_entropy", g.out_degree_entropy()),
        ("in_degree_entropy", g.in_degree_entropy()),
    ] {
        assert!(
            h.is_finite() && (0.0..=log2n + EPS).contains(&h),
            "{ctx}: {name}={h} hors de [0, log2({n})]"
        );
    }
    // Borne documentée [0, 1] (rustdoc : « normalized to [0, 1] by log2(n) »).
    let h_norm = g.normalized_in_degree_entropy();
    assert!(
        h_norm.is_finite() && (0.0..=1.0 + EPS).contains(&h_norm),
        "{ctx}: normalized_in_degree_entropy={h_norm} hors de [0, 1]"
    );
    // Entropy rate : 0 ≤ rate ≤ log2(n) pour toute distribution (borne math) ;
    // 0.0 sur graphe vide (rustdoc).
    let rate = g.random_walk_entropy_rate(200);
    assert!(
        rate.is_finite() && (0.0..=log2n + EPS).contains(&rate),
        "{ctx}: random_walk_entropy_rate={rate} hors de [0, log2({n})]"
    );
    // Transitivity = 3·#triangles / #triples connexes ∈ [0, 1] (borne math) ;
    // clustering local = 2·T_v / (d_v·(d_v-1)) ∈ [0, 1] par nœud (définition).
    let t = g.transitivity();
    assert!(
        t.is_finite() && (0.0..=1.0 + EPS).contains(&t),
        "{ctx}: transitivity={t} hors de [0, 1]"
    );
    for (id, c) in g.clustering_coefficient() {
        assert!(
            c.is_finite() && (0.0..=1.0 + EPS).contains(&c),
            "{ctx}: clustering_coefficient({id})={c} hors de [0, 1]"
        );
    }
    // Betweenness brut : chaque paire ordonnée (s,t) contribute ≤ 1 au total,
    // d'où 0 ≤ b(v) ≤ (n-1)(n-2) (borne math) ; version normalisée divisée
    // par (n-1)(n-2) = max possible (rustdoc) → [0, 1].
    for (id, b) in g.betweenness_centrality() {
        assert!(
            b.is_finite() && (0.0..=max_bw + EPS).contains(&b),
            "{ctx}: betweenness_centrality({id})={b} hors de [0, (n-1)(n-2)]"
        );
    }
    for (id, b) in g.betweenness_centrality_normalized() {
        assert!(
            b.is_finite() && (0.0..=1.0 + EPS).contains(&b),
            "{ctx}: betweenness_centrality_normalized({id})={b} hors de [0, 1]"
        );
    }
    // Closeness : borne de Wasserman–Faust [0, 1] (rustdoc).
    for (id, c) in g.closeness_centrality() {
        assert!(
            c.is_finite() && (0.0..=1.0 + EPS).contains(&c),
            "{ctx}: closeness_centrality({id})={c} hors de [0, 1] (Wasserman–Faust)"
        );
    }
    // Harmonic : somme de 1/d sur les ancêtres, chaque terme ≤ 1 et au plus
    // n-1 ancêtres → [0, n-1] (borne math).
    for (id, h) in g.harmonic_centrality() {
        assert!(
            h.is_finite() && (0.0..=(n - 1) as f64 + EPS).contains(&h),
            "{ctx}: harmonic_centrality({id})={h} hors de [0, n-1]"
        );
    }
    // Modularity (rustdoc) : Q(tous-dans-une) = 0, Q(singletons) ≤ 0, et borne
    // math générale -1 ≤ Q ≤ 1 (Q = Σ_c [l_c/m − (d_c/2m)²]).
    let ids = g.all_ids();
    let all_in_one: HashMap<i64, usize> = ids.iter().map(|&id| (id, 0)).collect();
    let q_all = g
        .modularity(&all_in_one)
        .expect("all-in-one partition covers the graph");
    assert!(
        q_all.is_finite() && q_all.abs() <= EPS,
        "{ctx}: modularity(all-in-one)={q_all} != 0 (documenté)"
    );
    let singletons: HashMap<i64, usize> = ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();
    let q_single = g
        .modularity(&singletons)
        .expect("singletons partition covers the graph");
    assert!(
        q_single.is_finite() && q_single <= EPS,
        "{ctx}: modularity(singletons)={q_single} > 0 (documenté ≤ 0)"
    );
    let louvain = g.louvain_communities(42);
    let q_louvain = g
        .modularity(&louvain)
        .expect("louvain partition covers the graph");
    assert!(
        q_louvain.is_finite() && (-1.0 - EPS..=1.0 + EPS).contains(&q_louvain),
        "{ctx}: modularity(louvain)={q_louvain} hors de [-1, 1]"
    );
}

/// Propriétés universelles épinglées sur des graphes aléatoires seedés
/// (multitarbres et DAGs, plusieurs graines × tailles × densités) : un seul
/// dépassement de borne indique un bug, indépendamment de toute fixture.
#[test]
fn measures_stay_within_documented_bounds_on_random_graphs() {
    for &seed in &[1u64, 7, 42] {
        for &n in &[5usize, 30, 100] {
            for &p in &[0.05f64, 0.2] {
                let mt = random_multitree::<i64>(n, p, seed);
                check_bounds(&mt, n, &format!("multitree n={n} p={p} seed={seed}"));
                let dg = random_dag::<i64>(n, p, seed);
                check_bounds(&dg, n, &format!("dag n={n} p={p} seed={seed}"));
            }
        }
    }
}
