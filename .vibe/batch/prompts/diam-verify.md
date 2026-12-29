# Tâche {{TASK_ID}} — vérification de la sonde « accord des détecteurs de diamants » (note vault 125)

Tu travailles dans un worktree Git DÉTACHÉ en LECTURE SEULE du dépôt
mirt-core, contenant les modifications d'un agent précédent : un nouveau
module de tests dans src/model.rs pinçant l'accord entre les deux
détecteurs de diamants `link_creates_diamond` (src/model.rs:823, par lien)
et `find_diamond` (src/model.rs:3128, global). Mission STRICTEMENT locale et
read-only : ne crée ni ne modifie aucun fichier du dépôt, ne commit rien,
aucun secret, pas de réseau, **ne touche pas au vault clin**. Cargo autorisé
(target/ gitignoré), exports dans /tmp.

## Mission de vérification

1. **Périmètre** : `git status --porcelain` (vide), `git rev-parse HEAD`,
   `git log --oneline -4`. Le worktree contient la branche PR 2 complète :
   le commit de tests `8fecd9f` « test(model): sonde anti-dérive accord
   des détecteurs de diamants… » (produit par l'agent write) suivi de
   commits **orchestrateur** (CHANGELOG EN/FR, kit batch) — ne juge que le
   commit de tests. Vérifie avec `git show 8fecd9f --stat` et
   `git show 8fecd9f -- src/model.rs` qu'il ne contient QUE des ajouts
   dans le nouveau module de tests `lot_diamond_agree_tests` de
   src/model.rs (aucun code de production modifié : les hunks doivent
   être dans le module de tests, pas dans les impls). Les commits
   CHANGELOG / .vibe/batch sont ceux de l'orchestrateur, hors périmètre
   de cette revue.
2. **Contrats** : lis le nouveau module de tests et croise avec le code :
   - test.seedé : générateur `random_multitree` (graphes sans diamant par
     construction sous Multitree), précondition `find_diamond().is_none()`,
     paires (u,v) avec u≠v, `!has_child(u,v)`, `!reaches(v,u)` (ajout
     acyclique uniquement) ; propriété `link_creates_diamond(u,v) ==
     find_diamond(g2).is_some()` où g2 = g + arête u→v par bypass ;
   - fixtures classiques (a) chaîne + 1→3, (b) arbre + 2→3 → true/Some ;
     (c) chaînes disjointes + 2→3 → false/None ; (d) exclusion documentée
     du candidat cyclique 3→1 ;
   - vérifie en relisant `link_creates_diamond` et `find_diamond` que ces
     attendus correspondent au code réel (signale toute divergence).
3. **Exécution** : `cargo test diamond_detectors` (verts, temps
d'exécution), `cargo test` (défaut) — relève les compteurs, 0 échec.
4. **Pertinence anti-dérive** : raisonne — ces tests échoueraient-ils si une
   refactor future (a) cassait `link_creates_diamond` (ex. suppression de la
   branche closure_fresh, inversion d'un `any`, oubli du `insert(v)` /
   `push(u)`) sans toucher `find_diamond`, (b) cassait `find_diamond`
   (ex. traitement du state 2 comme state 1) sans toucher
   `link_creates_diamond` ? Oui/non argumenté pour chaque cas, en citant les
   assertions concernées.
5. **Questions ouvertes** pour le mainteneur, s'il y en a.

## Réponse finale (français)

- Périmètre (conforme / écarts), HEAD ;
- contrats vérifiés point par point (avec références fichier:ligne) ;
- compteurs d'exécution ;
- anti-dérive (a)/(b) argumentée ;
- **verdict final : CONFORME ou NON CONFORME** (argumenté).
