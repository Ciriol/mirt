# Tâche {{TASK_ID}} — vérification indépendante des tests anti-dérive (Axe 1)

Tu travailles dans un worktree Git DÉTACHÉ en LECTURE SEULE du dépôt
mirt-core. Il contient les modifications d'un agent précédent : 3 tests
anti-dérive ajoutés dans `tests/p1_fallible_variants.rs` (Axe 1, note vault
124). Mission STRICTEMENT locale et read-only : ne crée ni ne modifie aucun
fichier du dépôt, ne commit rien, aucun secret, pas de réseau, et **ne
touche pas au vault clin** (~/Documents/Vaults-clin). Tu peux lancer cargo
(target/ est gitignoré) et écrire des exports dans /tmp.

## Contexte

Les patterns « délibérément distincts » (MR-6a/6b/6c) risquent la **dérive** :
un comportement corrigé dans une variante, pas dans l'autre. L'Axe 1 ajoute
3 tests dans `tests/p1_fallible_variants.rs` pour pinner le côté INFIAILLIBLE
des paires `filter`/`try_filter` et `transitive_reduction`/`try_transitive_reduction`
sur entrée incohérente (defaulting `E::default()`, dette P1 note 106), que
les tests existants ne couvraient pas. Fixture utilisée :
`weightless_link_graph()` (Graph<Dag, Node, i32>, nœuds 1..=3, lien 1→2
poids 42, lien weightless 1→3 via bypass `get_mut`).

## Mission de vérification

1. **Périmètre** : `git status --porcelain` et `git diff --stat` — seul
   `tests/p1_fallible_variants.rs` doit être modifié ; **aucun** fichier
   src/ ni Cargo.toml ni CHANGELOG touché. Note le HEAD (`git rev-parse HEAD`).
2. **Contenu** : lis le diff de `tests/p1_fallible_variants.rs` et vérifie
   que les 3 tests existent avec les noms et contrats imposés :
   - `filter_defaults_weight_on_weightless_kept_link` : `g.filter(|_| true)`
     conserve 1→3 avec `edge_weight(1,3) == Some(&0)` (défaut i32) et
     `edge_weight(1,2) == Some(&42)` ;
   - `transitive_reduction_defaults_weight_on_weightless_kept_edge` : mêmes
     assertions via `g.transitive_reduction()` ;
   - `infallible_defaults_vs_fallible_refuses_same_input` : test croisé —
     infaillible Ok avec défaut 0 ET `try_filter` Err
     `MissingWeight { origin: 1, destination: 3 }` sur la même fixture.
   Signale toute assertion manquante, affaiblie ou inventée.
3. **Exécution** : `cargo test --test p1_fallible_variants` (tous verts,
   y compris les tests préexistants) puis `cargo test` (config défaut,
   25 suites, 0 échec). Relève les compteurs.
4. **Pertinence anti-dérive** : raisonne sur le diff — ces tests échoueraient-ils
   si une refactor future (a) faisait dropper le lien weightless au lieu de le
   defaulter côté infaillible, (b) faisait defaulter au lieu de refuser côté
   try_*, (c) supprimait le tri déterministe ? Conclus par oui/non argumenté
   pour chaque cas.

## Réponse finale (français)

Verdict global (CONFORME / NON CONFORME), HEAD vérifié, périmètre (fichiers
touchés), conformity point par point des 3 tests, compteurs des commandes
exécutées, analyse anti-dérive (a)/(b)/(c), anomalies éventuelles.
