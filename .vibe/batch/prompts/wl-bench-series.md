# Tâche {{TASK_ID}} — série de benchs Criterion (baseline AVANT le changement WL)

Tu travailles dans un worktree Git dédié (branche `agent/batch-{{TASK_ID}}`) du dépôt
mirt-core (bibliothèque Rust de multitarbres/DAG, MSRV 1.89, dépôt : {{REPO_ROOT}}).
Mission strictement locale : **ne commit rien, ne push rien, n'ouvre aucune MR**,
aucun secret, pas de réseau, ne touche pas au vault clin (`~/Documents/Vaults-clin`).

Contexte : un lot parallèle modifie `src/model.rs` (passage au WL bidirectionnel pour
`canonical_hash`/`canonical_hash_fast`). Ta mission produit la **baseline AVANT** :
le code de ton worktree est le code actuel (enfants-seulement), c'est exactement ce
qu'il faut mesurer. Ne tente pas de prédire ni de simuler le code futur.

## Périmètre STRICT

Fichiers autorisés : `benches/bench.rs` (extension) et `benches/baseline-series.md`
(nouveau). Tout le reste est INTERDIT — notamment `Cargo.toml` (pas de nouvelle
cible [[bench]]), `src/`, `tests/`, `CHANGELOG*`.

## Mission

1. Lis `benches/bench.rs` en entier (style maison : `criterion_group!`,
   `bench_function`, graphes `random_multitree`/`random_dag` à graine fixe) et
   l'API publique réelle (src/lib.rs, modules) avant d'écrire — ne bench que des
   fonctions publiques qui existent.
2. Étends `benches/bench.rs` avec une **série de benchs** :
   - **Série hash multi-tailles** (cœur de la mission) : pour n ∈ {100, 500, 1000,
     2000} et p ∈ {0.02, 0.1} sur `random_multitree` (graine fixe 7) :
     `canonical_hash`, `canonical_hash_fast`, `dfs_sequence_hash`. Ajouter aussi
     `canonical_hash` sur `random_dag` (mêmes n/p, graine 7) — le hash s'y applique.
     Noms de benchs explicites, ex. `canonical_hash (multitree n=500 p=0.02)`.
   - **Hot paths non benchés à ce jour** (vérifier l'API publique) :
     `topological_order` (n=1000 et n=5000), `descendant_ids`/`ancestor_ids`
     (n=1000), `betweenness_centrality`/`closeness_centrality`/
     `harmonic_centrality` (n=200 et n=500), `modularity` + `louvain_communities`
     (n=100, graine 1 — Louvain est coûteux, rester petit),
     `in_degree_entropy`/`out_degree_entropy` (n=1000),
     `random_walk_entropy_rate` (n=100, iterations=200 — matrice dense O(n²),
     rester petit), `dijkstra`/`astar`/`dag_longest_path` sur graphe pondéré
     (n=500, poids via `link_weighted`), `natural_cmp` si public (tri de
     n=10000 chaînes).
   - Ne PAS supprimer ni modifier les benchs existants.
3. Vérifications : `cargo fmt --check`,
   `cargo clippy --all-targets --all-features -- -D warnings` (les benchs font
   partie de --all-targets ; les allows en tête de fichier existants restent).
   `cargo test --all-features` pour vérifier que rien n'est cassé.
4. **Exécution de la baseline** : lance la série avec des flags Criterion réduits
   pour borner le temps, ex.
   `cargo bench --bench bench -- --warm-up-time 1 --measurement-time 3 --sample-size 10`.
   Si le run complet dépasse ton time_limit, exécute par groupes (filtre substring
   Criterion, ex. `-- canonical_hash`) et consigne chaque groupe.
5. **Livrables** :
   - `benches/bench.rs` étendu (fmt + clippy verts) ;
   - `benches/baseline-series.md` : tableau des médianes mesurées par bench
     (nom exact du bench + médiane + unité), avec la commande exacte utilisée et
     la date — ce fichier servira de référence pour la comparaison APRÈS le
     changement WL ;
   - réponse finale en français : fichiers touchés, tableau des médianes (ou
     renvoi au fichier), commandes exécutées + verdicts, éventuels benchs non
     exécutés faute de temps (listés).

Contraintes : pas de unwrap/expect hors tests (les allows en tête de benches/
existent déjà pour expect — les conserver), MSRV 1.89 intact, pas de dépendance
nouvelle (criterion est déjà en dev-dependencies).
