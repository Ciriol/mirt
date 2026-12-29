# Tâche {{TASK_ID}} — sonde anti-dérive : accord des deux détecteurs de diamants (note vault 125)

Tu travailles dans un worktree Git dédié (branche `agent/batch-{{TASK_ID}}`)
du dépôt mirt-core (bibliothèque Rust de multitarbres/DAG, MSRV 1.89, SemVer
strict). Mission strictement locale : ne commit rien, ne push rien
(l'orchestrateur commit pour revue humaine), aucun secret, pas de réseau, et
**ne touche pas au vault clin** (~/Documents/Vaults-clin).

## Contexte (finding de session 2026-12-29, note vault 125)

mirt-core possède DEUX détecteurs de diamants délibérément distincts :

- `Graph::link_creates_diamond(u, v)` (src/model.rs:823, `pub(crate)`) :
  intersection ensembles anc(u)∪{u} × desc(v)∪{v} — utilisé PAR LIEN par
  `Multitree::check_link` (src/constraints.rs) pour refuser une arête qui
  fermerait un diamant ;
- `Graph::find_diamond()` (src/model.rs:3128, `pub(crate)`) : DFS 3 couleurs
  ancré sur les racines — utilisé GLOBALEMENT par `Multitree::check_global`
  / `check_invariants`.

Aucun test ne pine leur ACCORD (même sémantique « diamant », deux
implémentations) : une correction appliquée à l'un sans l'autre (dérive)
ne serait détectée nulle part. Ta mission : écrire le test différentiel qui
épingle cet accord.

## Mission — nouveau module de tests dans `src/model.rs` (tests unitaires, accès pub(crate))

Crée un NOUVEAU module de tests dans src/model.rs (convention maison
`mod lot_…_tests`, ex. `mod lot_diamond_agree_tests`), en AJOUT pur : aucun
code de production modifié. Deux tests (noms imposés) :

### 1. `diamond_detectors_agree_on_seeded_multitrees`

Propriété différentielle sur graphes seedés :

- générateur : `crate::random::random_multitree` (src/random.rs:178,
  signature `random_multitree<Ix: IndexType>(n: usize, p: f64, seed: u64)` —
  vérifie la signature exacte en lisant le code) ; graphe construit sous
  contraintes `Multitree` → **sans diamant par construction** ;
- précondition assertée : `g.find_diamond().is_none()` ;
- pour seeds dans `[42, 7, 123, 2026]` et n dans `[8, 16]` (ajoute n=32 avec
  ÉCHANTILLONNAGE déterministe des paires si tu veux, ex. un pas fixe — le
  test complet doit rester < 5 s) :
  pour chaque paire ordonnée (u, v) avec u ≠ v, `!g.has_child(u, v)` et
  **`!g.reaches(v, u)`** (précondition d'acyclicité : on ne teste que les
  ajouts qui ne créent pas de cycle — c'est le domaine de contrat de
  `check_link`, qui check le cycle AVANT le diamant) :
  1. `let per_link = g.link_creates_diamond(u, v);`
  2. construit `g2 = g.clone()` puis ajoute l'arête u→v par bypass interne
     (dans src/model.rs tu as accès aux champs privés ; sinon
     `g2.get_mut(u).unwrap().add_child(v);` et
     `g2.get_mut(v).unwrap().add_parent(u);` — mutators publics du trait
     `NodeData`, même mécanique que les fixtures existantes) ;
  3. `let global = g2.find_diamond().is_some();`
  4. `assert_eq!(per_link, global, "désaccord détecteurs (u={u}, v={v}, seed={seed}, n={n})")`.

Doc comment : épingle l'accord entre le détecteur par lien
(`link_creates_diamond`) et le détecteur global (`find_diamond`) — ce test
échoue si une refactor future corrige l'un sans l'autre (anti-dérive).
Explique en comment la précondition `!g.reaches(v, u)` (ajout acyclique
uniquement) et pourquoi `random_multitree` garantit des graphes sans
diamant.

### 2. `diamond_detectors_agree_on_classic_fixtures`

Fixtures construites à la main via l'API publique (`Graph<Multitree, Node, ()>`,
`add_node`, `link`) :

- (a) chaîne 1→2→3, candidat 1→3 : `link_creates_diamond(1,3)` = true et
  `find_diamond()` sur le graphe + arête = `Some` ;
- (b) arbre 1→2, 1→3, candidat 2→3 : true / `Some` ;
- (c) deux chaînes disjointes 1→2 et 3→4, candidat 2→3 : false / `None`
  (le graphe résultant 1→2→3→4 est une simple chaîne, sans diamant) ;
- (d) documente (comment + assert) que le candidat 3→1 sur la chaîne 1→2→3
  est EXCLU par la précondition `reaches(v, u)` (il créerait un cycle, pas un
  diamant) — c'est le contrat de `check_link` : cycle d'abord, diamant
  ensuite.

Pour (a)-(c), construis le graphe augmenté par bypass (`get_mut` +
`add_child`/`add_parent`) comme dans le test 1.

Vérifie d'abord en lisant le code de `link_creates_diamond` et
`find_diamond` que ces attendus correspondent bien au comportement actuel ;
si tu constates une divergence, décris-la dans ta réponse au lieu
d'inventer.

## Vérifications obligatoires

- `cargo test diamond_detectors` (tes 2 nouveaux tests verts ; relève le
  temps d'exécution) ;
- `cargo test` (config défaut) — 0 échec ;
- `cargo clippy --all-targets -- -D warnings` — vert ;
- `cargo fmt --check` — vert.

## Contraintes strictes

- Fichier autorisé : `src/model.rs`, **uniquement des ajouts dans ton
  nouveau module de tests**. Aucun code de production modifié, ni
  Cargo.toml, ni CHANGELOG (orchestrateur), ni .vibe/, ni tests/ d'intégration,
  ni autre module.
- N'ajoute aucune dépendance (proptest n'est PAS dans Cargo.toml — ne
  l'ajoute pas ; utilise les générateurs seedés du crate).
- Ne touche pas au vault clin.
- Si un comportement observé contredit la spec, décris-le dans ta réponse
  au lieu de changer la spec.

## Réponse finale (français)

Fichiers modifiés (nature : ajouts de tests uniquement ?), nom du module et
des 2 tests, nombre de paires testées, temps d'exécution, résultat de CHAQUE
commande, divergences éventuelles.
