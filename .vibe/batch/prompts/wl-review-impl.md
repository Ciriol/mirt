# Tâche {{TASK_ID}} — revue croisée du lot « WL bidirectionnel »

Tu travailles en **readonly** dans un worktree détaché du dépôt mirt-core
({{REPO_ROOT}}) : ne modifie aucun fichier. Aucun secret, pas de réseau, ne touche
pas au vault clin.

Contexte : la branche `{{IMPL_BRANCH}}` (mergée sur master) implémente le passage
au WL bidirectionnel pour `canonical_hash` / `canonical_hash_fast`, avec tests
`tests/hash_wl.rs`, rustdoc corrigée et CHANGELOG EN/FR. La spec validée
empirquement par le mainteneur (sondes hors dépôt, énumération exhaustive
n≤6) est :

- `canonical_hash` : WL itéré **bidirectionnel** (couleurs parents + enfants à
  chaque round), couleur initiale = label_hash(name, alias), plafond n rounds,
  break défensif `if next == color` conservé, hash final = H(couleurs triées) ;
- `canonical_hash_fast` : même boucle bidir mais **exactement 2 rounds** ;
- `bottom_up_labels` et `dfs_sequence_hash` : **inchangés** ;
- tests : T1 contre-exemple n=4 distingué (phase-0), T2 canari paire
  biregulière n=8 (collision documentée comme limite WL-1), T3 invariance par
  renumérotation d'ids + ordre d'insertion mélangé ;
- rustdoc : plus aucun claim « WL-1 adequate », « au plus n rounds », limite n=8
  documentée, référence arXiv:2208.04216 retirée (non supportive) ;
- CHANGELOG EN+FR : breaking documenté (valeurs de hash changent).

## Mission

Revue du diff de la branche `{{IMPL_BRANCH}}` par rapport à sa base (utilise
`git log`, `git diff` dans {{REPO_ROOT}} ; la branche est présente dans le dépôt).
Checklist :

1. **Fidélité à la spec** : le raffinement utilise bien parents ET enfants dans
   les deux fonctions ; fast = exactement 2 rounds ; full = plafond n rounds avec
   break défensif ; `bottom_up_labels`/`dfs_sequence_hash` non modifiés ;
   factorisation sans duplication excessive.
2. **Tests** : `tests/hash_wl.rs` présent avec T1/T2/T3 fidèles à la spec
   (vérifier les listes d'arêtes n=8, les assertions de non-isomorphie, le
   commentaire de limite sur T2) ; aucun test existant affaibli ou supprimé
   (comparer au diff) ; T1 assert bien la DISTINCTION post-fix.
3. **Rustdoc** : exacte vis-à-vis du code réel ; plus de « adequate » ; limite n=8
   documentée ; pas de référence cassée.
4. **CHANGELOG** : entrées EN et FR présentes, mêmes contenu, breaking explicite.
5. **Hygiène** : pas de `unwrap()`/`expect()` hors tests ajouté ; pas de
   dépendance nouvelle ; périmètre respecté (src/model.rs, tests/hash_wl.rs,
   CHANGELOG* uniquement).
6. **Comportement** (si le temps le permet) : exécuter
   `cargo test --all-features` et `cargo test --test hash_wl` dans ton worktree
   readonly et consigner les verdicts.

## Livrable (réponse finale, en français)

Constats classifiés **BLOQUANT / MAJEUR / MINEUR / INFO** avec preuves
(fichier:ligne, extrait de diff), puis verdict global (GO / GO avec réserves /
NO-GO) et liste des points à corriger avant merge. Ne rien modifier.
