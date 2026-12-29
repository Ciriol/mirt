# Tâche {{TASK_ID}} — Axe 2 : sondes anti-dérive mineures (note vault 124)

Tu travailles dans un worktree Git dédié (branche `agent/batch-{{TASK_ID}}`)
du dépôt mirt-core (bibliothèque Rust de multitarbres/DAG, MSRV 1.89, SemVer
strict). Mission strictement locale : ne commit rien, ne push rien
(l'orchestrateur commit pour revue humaine), aucun secret, pas de réseau, et
**ne touche pas au vault clin** (~/Documents/Vaults-clin).

## Contexte

L'Axe 1 (PR #115, mergée) a pinné le côté infaillible des paires
filter/TR sur entrée incohérente. L'Axe 2 ajoute deux sondes mineures
documentées dans la note vault 124 :

- le déterminisme du **premier témoin `MissingWeight`** de
  `try_transitive_reduction` avec **plusieurs** liens weightless (le test
  équivalent existe pour `try_filter` :
  `try_filter_error_witness_is_deterministic` dans src/model.rs, qui
  utilise deux liens weightless 1→3 et 1→4 et 8 répétitions) ;
- la **normalisation clé/id** de la boucle de copie de nœuds **inline**
  d'`union` (elle itère `other` dans une base `self.clone()` — forme
  délibérément distincte de `copy_ids_into`, laissée inline en MR-6c
  élargi) sur entrée incohérente.

## Mission

### S1 — dans `tests/p1_fallible_variants.rs` (fichier d'intégration, API publique uniquement)

Ajoute le test `try_transitive_reduction_first_witness_deterministic`
(miroir de `try_filter_error_witness_is_deterministic`) :

- construis un `Graph<Dag, Node, i32>` avec les nœuds 1..=4 ;
- `g.link_weighted(1, 2, 42).unwrap()` (lien valide pondéré) ;
- crée **deux** liens weightless via le bypass public, dans l'ordre
  inverse du tri : `g.get_mut(1).unwrap().add_child(4);` puis
  `g.get_mut(1).unwrap().add_child(3);` (children non triés : [2,4,3]) ;
- répète 8 fois : `match g.try_transitive_reduction() {`
  `Err(LinkError::MissingWeight { origin, destination }) =>`
  `assert_eq!((origin, destination), (1, 3)),`
  `other => panic!(...) }` ;
- doc comment : sur cette fixture les deux arêtes weightless sont
  non redondantes (aucun autre enfant de 1 n'atteint 3 ni 4), donc
  conservées, et le check de poids tire en premier sur (1,3) grâce au tri
  interne des ids/enfants — le témoin doit être (1,3) à chaque répétition,
  quel que soit l'ordre d'insertion.

Vérifie d'abord en lisant le code de `try_transitive_reduction`
(src/model.rs) que ce comportement est bien celui du code actuel ; si tu
constates une divergence, décris-la dans ta réponse au lieu d'inventer.

### S2 — dans `src/model.rs`, module de tests `mod lot_b_regression_tests` (construction par struct literal uniquement possible là)

Ajoute le test `union_inline_copy_normalizes_key_id_mismatch` :

- avec les helpers locaux `node(id, parents, children)` et `graph(nodes)`,
  construis `other` incohérent : `nodes.insert(5, node(7, vec![], vec![]));`
  (clé de map 5, id de nœud 7) ;
- `let g: Graph = Graph::new();` (graphe vide, ids disjoints) ;
- `let out = g.union(&other).unwrap();` puis assert :
  - `out.nodes().len() == 1` ;
  - `out.nodes().contains_key(&5)` et `out.nodes()[&5].id() == 5`
    (la boucle inline d'union fait `set_id(id)` depuis la clé de map →
    normalise le décalage clé/id incohérent) ;
  - `!out.nodes().contains_key(&7)`.
- doc comment : épingle la normalisation clé/id de la boucle de copie
  **inline** d'union (forme délibérément distincte de `copy_ids_into`,
  MR-6c élargi) — ce test échoue si une refactor future la remplace par
  un helper qui ne re-sette pas l'id depuis la clé.

**Contrainte S2** : tu touches le module de tests `lot_b_regression_tests`
de src/model.rs — **uniquement des ajouts de tests**, aucun code de
production. Ne touche pas aux fonctions LCA (lowest_common_ancestor(s),
model.rs ~1288-1332) ni à aucun autre module.

## Vérifications obligatoires

- `cargo test --test p1_fallible_variants` (S1 + tests existants, tout vert) ;
- `cargo test union_inline_copy_normalizes_key_id_mismatch` (S2 vert) ;
- `cargo test` (config défaut) — suites vertes, 0 échec ;
- `cargo clippy --all-targets -- -D warnings` — vert.

## Contraintes strictes

- Fichiers autorisés : `tests/p1_fallible_variants.rs` (ajout S1) et
  `src/model.rs` module `lot_b_regression_tests` uniquement (ajout S2).
  **Aucun code de production modifié**, ni Cargo.toml, ni CHANGELOG
  (orchestrateur), ni .vibe/, ni autres modules de tests.
- N'ajoute aucune dépendance. Ne touche pas au vault clin.
- Si un comportement observé contredit la spec, décris-le dans ta réponse
  au lieu de changer la spec.

## Réponse finale (français)

Fichiers modifiés (avec nature des changements : tests uniquement ?),
noms des 2 tests, résultat de CHAQUE commande, divergences éventuelles.
