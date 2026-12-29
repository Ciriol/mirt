# Tâche {{TASK_ID}} — WL bidirectionnel pour canonical_hash / canonical_hash_fast (breaking pre-1.0 documenté)

Tu travailles dans un worktree Git dédié (branche `agent/batch-{{TASK_ID}}`) du dépôt
mirt-core (bibliothèque Rust de multitarbres/DAG, MSRV 1.89, SemVer strict, dépôt :
{{REPO_ROOT}}). Mission strictement locale : **ne commit rien, ne push rien, n'ouvre
aucune MR** (le mainteneur relit le worktree et ouvre la MR lui-même), aucun secret,
pas de réseau, et **ne touche pas au vault clin** (`~/Documents/Vaults-clin`).

Conventions AGENTS.md impératives : pas de `unwrap()`/`expect()` hors tests
(`clippy::unwrap_used = deny`), docs rustdoc obligatoires et EXACTES vis-à-vis du code
sur tout item public modifié, tests unitaires dans `src/` ou intégration dans `tests/`,
pas de dépendance nouvelle, build MSRV 1.89 intact, `cargo fmt`. Ce dépôt est
fail-closed par contrat. Le présent prompt AUTORISE explicitement le breaking change
décrit ci-dessous (pre-1.0) : il DOIT être documenté dans CHANGELOG.md ET
CHANGELOG.fr.md. Tout autre breaking change : STOP, signale-le sans le faire.

## Contexte scientifique (validé empiriquement par le mainteneur, sondes hors dépôt)

L'audit 2026-12-29 a falsifié le claim d'adéquation de `canonical_hash` :
- contre-exemple n=4 : A={1→3, 2→3, nœud 4 isolé} vs B={1→4, 2→3} — multitarbres
  valides, non isomorphes (in-degrés [0,0,0,2] vs [0,0,1,1]), même hash actuel ;
- énumération exhaustive : 70 collisions à n≤6 (1 à n=4, 8 à n=5, 61 à n=6) ;
- cause : raffinement « enfants-seulement », structure parente invisible.

Variante validée par énumération exhaustive (noms identiques, pire cas) : le WL
**bidirectionnel** (couleurs des parents ET des enfants à chaque round) donne
**0 collision à n=4,5,6 et 0 violation d'invariance**. Limite théorique prouvée :
AUCUN WL-1 n'est adéquat en général — la paire biregulière n=8 (C8 alterné vs
2×C4 alterné, multitarbres valides non isomorphes) collisionne pour toutes les
variantes WL-1.

Design « fast » validé : WL bidir itéré plafonné à **2 rounds de raffinement** →
0 collision n≤6, distingue le contre-exemple n=4, invariance préservée. (Le design
« deux passes up/down » a été testé et REJETÉ : 2 collisions à n=6.)

## Spécification STRICTE

1. **`canonical_hash`** (src/model.rs) : WL bidir itéré. Couleur initiale =
   `label_hash(name, alias)` (inchangé). Chaque round :
   `next[v] = H(color[v], couleurs des parents triées, couleurs des enfants triées)`.
   Plafond : `n` rounds (n = nombre de nœuds), en conservant le break défensif
   `if next == color`. Hash final = H(couleurs finales triées).
2. **`canonical_hash_fast`** : même boucle bidir mais **exactement 2 rounds de
   raffinement** (pas de break nécessaire), hash final = H(couleurs triées). Ne
   réutilise plus `bottom_up_labels`.
3. **Factorisation souhaitée** : un helper privé commun (ex.
   `wl_bidir_colors(max_rounds)`) pour éviter la duplication entre les deux
   fonctions.
4. **`bottom_up_labels` et `dfs_sequence_hash` : HORS PÉRIMÈTRE** — ne pas les
   modifier (dfs_sequence_hash garde ses valeurs actuelles et sa doc).

## Tests obligatoires (phase-0 : écrire et exécuter AVANT la modif)

Nouveau fichier `tests/hash_wl.rs` (API publique uniquement) :

- **T1 (régression n=4)** : construire A={1→3,2→3,4 isolé} et B={1→4,2→3} avec
  noms identiques « x » (Graph<Multitree>) ; assert `check_invariants()` vide pour
  les deux ; assert non-isomorphes via multisets d'in-degrés triés différents ;
  assert `canonical_hash(A) != canonical_hash(B)` ET
  `canonical_hash_fast(A) != canonical_hash_fast(B)`. **AVANT la modif ce test
  ÉCHOUE (collision)** — consigner les valeurs dans la réponse finale.
- **T2 (canari de la limite WL-1, n=8)** : construire C8 alterné et 2×C4 alterné
  (arêtes 1-based ci-dessous) ; assert valides (`check_invariants` vide) ; assert
  non isomorphes (C8 : `descendant_ids(1)` couvre les 7 autres nœuds ; 2×C4 : seulement
  3) ; assert `canonical_hash` égaux ET `canonical_hash_fast` égaux, avec commentaire
  explicite : « limite documentée de WL-1 : tout WL-1 collisionne sur cette paire ;
  si la méthode passe un jour à 2-WL ou labeling canonique, ce test doit être mis à
  jour consciemment ». Ce test passe AVANT et APRÈS (canari, pas phase-0).
- **T3 (invariance documentée)** : sur `random_multitree` seedés (10 graines, n=8),
  permutation déterministe des ids (LCG dans le test) + ordre d'insertion des liens
  mélangé, reconstruire le graphe (mêmes noms) et assert `canonical_hash` et
  `canonical_hash_fast` identiques avant/après. Ce test épingle le claim documenté
  « invariant under node-id renumbering » qui n'avait aucun test. Passe AVANT et
  APRÈS.

Arêtes n=8 (ids 1-based) :
- C8 alterné : (1,5),(2,5),(2,6),(3,6),(3,7),(4,7),(4,8),(1,8)
- 2×C4 alterné : (1,5),(2,5),(2,6),(1,6),(3,7),(4,7),(4,8),(3,8)

## Doc obligatoire (rustdoc exact vis-à-vis du code)

- `canonical_hash` : SUPPRIMER « Sufficient to compare multitrees up to structure
  (the multitree property makes WL-1 adequate here) » et la référence
  arXiv:2208.04216 (non supportive : ce papier traite de l'apprentissage par
  requêtes de chemins). Décrire : WL-1 **bidirectionnel** (parents+enfants) ;
  couleur initiale = (name, alias) donc le hash compare structure+noms ; invariant
  sous renumérotation d'ids et ordre des voisins ; « au plus n rounds » (le break sur
  égalité de valeurs est défensif et ne se produit génériquement jamais) ; limite
  documentée : paire biregulière n=8 indistinguable par tout WL-1 (voir
  tests/hash_wl.rs). Référence appropriée si vous en mettez une : Weisfeiler &
  Lehman 1968.
- `canonical_hash_fast` : décrire « 2 rounds de raffinement bidirectionnel » (plus
  « single bottom-up pass »), même invariance, même limite documentée.

## CHANGELOG (breaking pre-1.0, obligatoire EN + FR, même contenu)

Section `[Unreleased]` : entrée décrivant le passage au WL bidirectionnel pour
`canonical_hash` (≤ n rounds) et `canonical_hash_fast` (2 rounds) ; **BREAKING :
toutes les valeurs de hash de ces deux fonctions changent** ; `dfs_sequence_hash`
et `bottom_up_labels` inchangés ; motivation (collisions enfants-seulement,
contre-exemple n=4, 70 collisions à n≤6) ; limite WL-1 documentée (paire n=8).

## Périmètre STRICT

Fichiers autorisés : `src/model.rs`, `tests/hash_wl.rs` (nouveau), `CHANGELOG.md`,
`CHANGELOG.fr.md`. Tout le reste est INTERDIT (notamment `benches/` — lot parallèle —,
et `src/entropy.rs`, `src/date.rs`, `Cargo.toml`).

## Protocole (dans l'ordre, chaque étape documentée dans la réponse finale)

1. **Phase-0** : écrire T1/T2/T3, exécuter `cargo test --test hash_wl`, constater :
   T1 ÉCHOUE (valeurs de collision consignées), T2/T3 passent.
2. **Perfs AVANT** : `cargo bench --bench bench -- --warm-up-time 1 --measurement-time 3 --sample-size 10`
   en filtrant sur les benchs hash (canonical_hash, canonical_hash_fast) — consigner
   les médianes. Si le run complet est trop long, filtrer avec le substring
   (ex. `cargo bench --bench bench -- canonical_hash --warm-up-time 1 --measurement-time 3 --sample-size 10`).
3. **Modification** selon la spécification.
4. **Tests APRÈS** (tous verts) : `cargo test --test hash_wl`,
   `cargo test --all-features`, `cargo test` (défaut),
   `cargo test --features node-link-json,graphml,petgraph-compat`,
   `cargo fmt --check`,
   `cargo clippy --all-targets --all-features -- -D warnings`,
   `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features`,
   `cargo +1.89.0 test --all-features` (MSRV 1.89).
5. **Perfs APRÈS** : mêmes commandes bench qu'à l'étape 2, tableau avant/après avec
   variation en %. Le surcoût du bidir est ASSUMÉ : il doit être quantifié
honnêtement, pas caché.

## Réponse finale (en français)

Diff résumé (fichiers/lignes) ; valeurs phase-0 AVANT/APRÈS pour T1/T2/T3 ; verdict
de CHAQUE commande de vérification (copie) ; tableau perfs avant/après avec
variations % ; entrées CHANGELOG ajoutées ; tout point de contrat à arbitrer
(signale-le, ne l'élargis pas).
