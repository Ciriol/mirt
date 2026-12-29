# Exemple — lignée d'algorithme génétique en mirt (cas d'usage réel) — {{TARGET}}

Contexte : tu es l'agent testgen de mirt-core (conventions AGENTS.md dans tes instructions). Mode write, worktree dédié sur branche `agent/batch-ex-ga-lineage`.

## Mission

Créer un exemple bout-en-bout `examples/ga_lineage.rs` montrant mirt pour un **algorithme génétique** : la lignée de la population modélisée comme un DAG (individu = nœud, arête parent → enfant, crossover = 2 parents = diamant → `Graph<Dag>`, PAS `Multitree` strict).

Following the existing pattern (`examples/demos/{cidr,vault}.rs` + thin binary, `#[path = "demos/mod.rs"] mod demos;`) :

1. `examples/demos/ga.rs` — logique réutilisable + `#[cfg(test)] mod tests` :
   - payload `Genome` (ex. Vec<u8> ou petit struct) utilisé via **`PayloadNode<Genome>`** (nouveau wrapper, MR #97) ;
   - construction fail-closed d'une lignée factice (seed fixe, reproductible) via `GraphBuilder` ou `add_node`/`link_weighted` (poids = coût ou delta de fitness, `f64`) ;
   - démo des requêtes : `lowest_common_ancestors` (mixage de 2 individus), `max_antichain` (pool d'individus évaluables en parallèle), `dag_longest_path_weighted` (profondeur de lignée), `immediate_dominators` (goulots), `betweenness_centrality_normalized` (hubs) ;
   - test unitaire : la lignée construite classifie `ConstraintClass::Dag` (si diamant) et jamais `Cyclic` ; `max_antichain` résultat déterministe et antichain valide (`is_antichain` true).
2. `examples/ga_lineage.rs` — binaire fin qui construit la lignée et imprime un résumé déterministe (counts + LCA + taille max antichain + longueur chemin critique), style `examples/cidr_lpm.rs`.
3. Enregistrer `pub mod ga;` dans `examples/demos/mod.rs`.

## Consignes

- Aucune dépendance nouvelle (pas de petgraph en dev-dep) ; MSRV 1.89 ; pas de unwrap()/expect() hors tests ; rustdoc EN sur les items publics du module demo si publics.
- Vérifications à exécuter et à rapporter : `cargo test --examples --all-features` (les tests des demos doivent tourner — CI fait exactement ça), `cargo test` (défaut), `cargo clippy --all-targets --all-features -- -D warnings`, `cargo fmt --check`, `cargo run --example ga_lineage --all-features` (sortie déterministe).
- Ne touche à aucun autre fichier que `examples/demos/ga.rs`, `examples/ga_lineage.rs`, `examples/demos/mod.rs`. Ne committe rien, ne push rien. Ne lis aucune clé API.
- Livrable : résumé en français dans ta réponse finale (fichiers, API mirt utilisées, commandes + résultats).
