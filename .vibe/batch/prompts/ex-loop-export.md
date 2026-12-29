# Exemple — boucles indépendantes exportables sur un cluster (cas d'usage réel) — {{TARGET}}

Contexte : tu es l'agent testgen de mirt-core (conventions AGENTS.md dans tes instructions). Mode write, worktree dédié sur branche `agent/batch-ex-loop-export`.

## Mission

Créer un exemple bout-en-bout `examples/loop_export.rs` montrant mirt pour l'**analyse de code** : repérer les boucles indépendantes qu'on peut exporter sur un cluster de calcul.

Pipeline à démontrer (self-contained, AUCUNE dépendance nouvelle — pas de petgraph en dev-dep) :

1. `examples/demos/loops.rs` — logique + `#[cfg(test)] mod tests` :
   - un petit **CFG factice mais réaliste** (cyclique : contient des boucles), en dur, ex. nœuds 1..8 avec arêtes incluant des back-edges ;
   - **condensation SCC** par un petit Kosaraju/Tarjan inline (~30-40 lignes) → le DAG de condensation (une boucle = 1 nœud SCC) ;
   - import du DAG de condensation dans mirt : `Graph<Dag, PayloadNode<LoopInfo>, f64>` via `GraphBuilder` (construction fail-closed), poids = FLOPs estimés par boucle ; `LoopInfo { label, flops, has_shared_writes: bool }` ;
   - requêtes démo : `max_antichain` + `is_antichain` (**lot de boucles exportables en parallèle**), `min_chain_cover` (**nombre min de vagues** = makespan), `dag_longest_path_weighted` (**chemin critique**), `immediate_dominators` (boucles épinglées), `classify_constraints` sur la condensation (doit être `Multitree` ou `Dag`, jamais `Cyclic`) ;
   - test unitaire : la condensation d'un CFG avec boucles est acyclique (`ConstraintClass` != Cyclic), le max_antichain est bien une antichaîne, et deux boucles en `@plt` (hors SCC, sans chemin) sont dans des composantes indépendantes.
2. `examples/loop_export.rs` — binaire fin, sortie déterministe : liste des boucles (SCC), le lot parallèle max, les vagues, le chemin critique.
3. Enregistrer `pub mod loops;` dans `examples/demos/mod.rs`.

## Consignes

- Aucune dépendance nouvelle ; MSRV 1.89 ; pas de unwrap()/expect() hors tests ; rustdoc EN sur items publics du module demo.
- Vérifications à exécuter et rapporter : `cargo test --examples --all-features`, `cargo test`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo fmt --check`, `cargo run --example loop_export --all-features` (sortie déterministe).
- Ne touche à aucun autre fichier que `examples/demos/loops.rs`, `examples/loop_export.rs`, `examples/demos/mod.rs`. Ne committe rien, ne push rien. Ne lis aucune clé API.
- Livrable : résumé en français dans ta réponse finale (pipeline, API mirt utilisées, commandes + résultats).
