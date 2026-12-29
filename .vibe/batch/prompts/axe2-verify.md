# Tâche {{TASK_ID}} — vérification Axe 2 (sondes anti-dérive mineures)

Tu travailles dans un worktree Git DÉTACHÉ en LECTURE SEULE du dépôt
mirt-core, contenant les modifications d'un agent précédent (Axe 2, note
vault 124) : deux tests de sonde ajoutés — S1 dans
`tests/p1_fallible_variants.rs`, S2 dans le module de tests
`lot_b_regression_tests` de `src/model.rs`. Mission STRICTEMENT locale et
read-only : ne crée ni ne modifie aucun fichier du dépôt, ne commit rien,
aucun secret, pas de réseau, **ne touche pas au vault clin**. Cargo autorisé
(target/ gitignoré), exports dans /tmp.

## Mission de vérification

1. **Périmètre** : `git status --porcelain`, `git diff --stat`,
   `git diff src/model.rs` — vérifier que src/model.rs ne contient que des
   **ajouts dans le module de tests `lot_b_regression_tests`** (aucun code
   de production modifié : les hunks doivent être dans le module de tests,
   pas dans les impls) ; que seul `tests/p1_fallible_variants.rs` est
   touché par ailleurs ; aucun Cargo.toml / CHANGELOG / .vibe. Note le HEAD.
   Vérifie aussi que les fonctions LCA (lowest_common_ancestor(s)) sont
   intactes dans le diff.
2. **Contrats S1** (`try_transitive_reduction_first_witness_deterministic`
   dans tests/p1_fallible_variants.rs) : fixture Graph<Dag, Node, i32>
   nœuds 1..=4, lien pondéré 1→2 (42), deux liens weightless 1→4 puis 1→3
   via `get_mut` (ordre inverse du tri), 8 répétitions de
   `try_transitive_reduction()` avec témoin asserté `(1, 3)` à chaque fois.
   Vérifie en lisant src/model.rs que ce contrat correspond au code
   (tri interne des ids/enfants, check de poids après le check de
   redondance, arêtes non redondantes sur cette fixture).
3. **Contrat S2** (`union_inline_copy_normalizes_key_id_mismatch` dans
   `mod lot_b_regression_tests` de src/model.rs) : `other` construit par
   struct literal avec clé 5 / id nœud 7, `g` vide, `g.union(&other)` →
   assert nœud clé 5 avec id 5 (normalisation `set_id` de la boucle inline
   d'union), pas de clé 7. Vérifie contre le code inline d'`union`.
4. **Exécution** : `cargo test --test p1_fallible_variants`,
   `cargo test union_inline_copy_normalizes_key_id_mismatch`,
   `cargo test` (défaut) — relève les compteurs, tout doit être vert.
5. **Revérif contrats path_to / dag_longest_path (S3, analyse)** : lis
   `ShortestPaths::path_to` (src/shortest_path.rs) et la reconstruction de
   `dag_longest_path`, puis cherche dans les tests (src/shortest_path.rs,
   src/model.rs, tests/) ceux qui pinnent chaque contrat
   (path_to : None sur pred cyclique / borne dist.len ; dag_longest_path :
   break silencieux borné order.len). Conclus : existe-t-il un test qui
   suppose l'un des deux contrats à la place de l'autre (confusion) ?
   Réponds par oui/non argumenté avec références fichier:ligne.
6. **Pertinence anti-dérive** : pour S1 et S2, raisonne — ces tests
   échoueraient-ils si une refactor future (a) supprimait le tri interne
   de try_transitive_reduction, (b) remplaçait la boucle inline d'union
   par `copy_ids_into` sans set_id depuis la clé ? Oui/non argumenté.

## Réponse finale (français)

Verdict global (CONFORME / NON CONFORME), HEAD, périmètre détaillé
(fichiers + nature test-only), conformité S1/S2 point par point, compteurs
d'exécution, résultat de la revérif S3 (avec références), analyse
anti-dérive (a)/(b), anomalies.
