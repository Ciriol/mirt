# Docs — complexité de check_link + warning try_undirected en rustdoc (issue #82, points 3+5) — {{TARGET}}

Contexte : tu es l'agent docs de mirt-core (conventions AGENTS.md dans tes instructions). Mode write, worktree dédié sur branche `agent/batch-docs-rustdoc-complexity`.

## Mission (issue #82)

3. **Complexité de `Constraints::check_link`** : ajouter une doc rustdoc `# Complexity` (section standard) sur le trait `Constraints::check_link` (src/constraints.rs ~ligne 38) ET sur chaque impl concrète (`Multitree`, `Dag`, `DateRooted<C>`) avec la vraie complexité mesurée/documentée (vérifier dans le code : `reaches` = O(V+E) via clôture transitive maintenue, etc. — ne pas inventer, lire `docs/benchmarks.md` pour les chiffres existants ~35,8 µs/link et ~164 ns/link).
5. **Warning petgraph undirected** : renforcer la visibilité du piège `try_undirected()` / `try_undirected_compacted()` dans le rustdoc crate-level de src/lib.rs (déjà mentionné ~lignes 23-24) : s'assurer qu'il est dans le panorama d'ouverture ET dans un bloc `# Example` ou une section dédiée visible sur docs.rs, sans alourdir.

## Consignes

- Rustdoc en ANGLAIS, exact et vérifié contre le code ; `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features` doit rester vert ; aucun changement de comportement.
- Ne committe rien, ne push rien : modifications dans le working tree pour revue humaine. Ne lis aucune clé API.
- Livrable : résumé en français dans ta réponse finale (items documentés, complexités retenues avec justification fichier:ligne, commandes exécutées + résultats).
