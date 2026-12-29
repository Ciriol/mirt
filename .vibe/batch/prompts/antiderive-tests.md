# Tâche {{TASK_ID}} — tests de contrat anti-dérive (Axe 1, note vault 124)

Tu travailles dans un worktree Git dédié (branche `agent/batch-{{TASK_ID}}`)
du dépôt mirt-core (bibliothèque Rust de multitarbres/DAG, MSRV 1.89, SemVer
strict). Mission strictement locale : ne commit rien, ne push rien
(l'orchestrateur commit pour revue humaine), aucun secret, pas de réseau, et
**ne touche pas au vault clin** (~/Documents/Vaults-clin) — l'orchestrateur
consolide les notes vault lui-même.

## Contexte

Les patterns laissés inline « délibérément distincts » (MR-6a/6b/6c) ont un
risque de **dérive** : un comportement corrigé dans une variante, pas dans
l'autre. Le côté fail-closed des paires `filter`/`try_filter` et
`transitive_reduction`/`try_transitive_reduction` est pinné par
`tests/p1_fallible_variants.rs` (témoins `MissingWeight` exacts, accord sur
entrée valide via `canonical_hash`). Le côté **infaillible** sur entrée
**incohérente** — le defaulting `E::default()` documenté comme dette P1
(note 106) dans les rustdoc — n'est pinné nulle part. Ta mission : ajouter
3 tests qui épinglent ce côté infaillible et le contrat différentiel.

## Mission

Dans `tests/p1_fallible_variants.rs` (fichier existant, en-tête
`#![allow(clippy::unwrap_used, clippy::expect_used)]` déjà présent),
**réutilise la fixture `weightless_link_graph()` déjà définie dans ce
fichier** (graphe `Graph<Dag, Node, i32>` : nœuds 1..=3, lien valide 1→2
poids 42, lien weightless 1→3 créé via le bypass public `get_mut`) et
ajoute EXACTEMENT ces 3 tests (noms et assertions imposés — ce sont les
contrats à pinner, ne les réinvente pas) :

1. `filter_defaults_weight_on_weightless_kept_link` — sur la fixture,
   `let out = g.filter(|_| true);` puis assert :
   - `out.has_child(1, 3)` (le lien weightless est CONSERVÉ côté infaillible) ;
   - `out.edge_weight(1, 3) == Some(&0)` (poids defaulté à `i32::default()`) ;
   - `out.edge_weight(1, 2) == Some(&42)` (le lien valide garde son poids).
   Doc comment : épingle le côté infaillible du contrat délibérément
   distinct (dette P1 note 106) — l'infaillible defaulte, le fail-closed
   refuse.

2. `transitive_reduction_defaults_weight_on_weightless_kept_edge` — sur la
   fixture, `let out = g.transitive_reduction();` puis les mêmes assertions
   (1→3 n'est pas redondant sur cette fixture : aucun autre enfant de 1
   n'atteint 3 → l'arête est conservée avec poids defaulté 0 ;
   `out.edge_weight(1, 2) == Some(&42)`).

3. `infallible_defaults_vs_fallible_refuses_same_input` — test croisé sur la
   MÊME fixture, explicitant le contrat différentiel en un seul test :
   - `let infallible = g.filter(|_| true);` → Ok, `infallible.edge_weight(1, 3) == Some(&0)` ;
   - `match g.try_filter(|_| true) { Err(LinkError::MissingWeight { origin, destination }) => assert_eq!((origin, destination), (1, 3)), other => panic!(...) }`.
   Doc comment : même entrée incohérente, deux contrats délibérément
   différents — ce test échoue si une refactor future unifie les
   comportements.

Ajoute une ligne d'en-tête de section si utile (commentaire `// Axe 1
anti-dérive (note vault 124) : côté infaillible des paires filter/TR`).

## Vérifications obligatoires

- `cargo test --test p1_fallible_variants` — tous les tests du fichier
  (existants + tes 3 nouveaux) passent ;
- `cargo test` (config défaut) — 25 suites vertes, 0 échec ;
- `cargo clippy --all-targets -- -D warnings` — vert.

## Contraintes strictes

- Ne modifie QUE `tests/p1_fallible_variants.rs` (ajout des 3 tests + éventuel
  commentaire de section). **Aucun changement dans src/** (code de production
  intouché), ni dans les autres fichiers de tests, ni Cargo.toml, ni
  CHANGELOG (l'orchestrateur s'en charge), ni .vibe/.
- N'ajoute aucune dépendance.
- Si un test échoue, itère en corrigeant TES tests (pas src/) ; si le
  comportement observé contredit la spec ci-dessus, décris-le précisément
  dans ta réponse au lieu de changer la spec.

## Réponse finale (français)

Fichiers modifiés, noms des 3 tests ajoutés, résultat de CHAQUE commande de
vérification, et toute divergence entre le comportement observé et la spec.
