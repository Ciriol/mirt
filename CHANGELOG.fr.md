# Changelog

Tous les changements notables de mirt-core sont documentés dans ce fichier.

Le format est basé sur [Keep a Changelog](https://keepachangelog.com/fr/1.0.0/),
et ce projet adhère au [Semantic Versioning](https://semver.org/lang/fr/).

🇬🇧 [English version](CHANGELOG.md)

## [0.14.1] — 2026-12-21

### Corrigé
- *(model)* Audit de sécurité lot C — échappement XML, `transitive_reduction` polynomiale (alertes #4, #6)

Lot C de l'audit de sécurité (PR #18), qui termine l'audit code-scanning
de 14 alertes commencé en v0.14.0 :

- **Injection XML dans `to_graphml` (alerte #4, CWE-91)** : labels et ids
  désormais échappés XML (`&`, `<`, `>` en contenu, plus `"` dans les
  attributs) — un payload dont le Debug contient du markup XML ne peut
  plus injecter d'éléments dans l'export GraphML.
- **Complexité exponentielle de `transitive_reduction` (alerte #6,
  CWE-407)** : la redondance est désormais décidée par une requête de
  reachabilité (BFS early-exit) au lieu d'énumérer tous les chemins —
  polynomial sur toute entrée au lieu d'exponentiel (2^k) sur diamants
  empilés d'un DAG général. Sémantique identique sur graphes valides, et
  ~28 % plus rapide sur le bench n=1000 (140 ms → 102 ms).
- Alerte #5 (`to_dot`) dismissed en faux positif pour le payload par
  défaut (contrainte documentée en doc-comment) ; issue #15 (`Deserialize`
  validant) fermée en « not planned » — une note de sécurité dans la doc
  de `Graph` recommande désormais d'appeler `check_invariants()` après
  désérialisation d'une entrée non fiable.

### Changé
- *(shortest_path)* Récupération du surcoût des gardes de sécurité sur les plus longs chemins
- *(model)* Suppression du done-set Kahn — la map indeg porte l'état du parcours
- *(shortest_path)* Filtre des endpoints fantômes à la sélection de end au lieu du garde par arête

Follow-ups de performance (PR #16, #19) récupérant le coût en constantes
des gardes de sécurité de la v0.14.0, sans affaiblir aucune garantie
(tous les tests de régression passent). Mesuré contre la baseline
v0.13.0 : **chaque benchmark est désormais au niveau ou en dessous de la
baseline d'avant les fixes** (dans la bande de bruit ±5 %), et
`dag_longest_path_weighted` est **63 % plus rapide** qu'avant tout fix.
Détails : [docs/benchmarks.fr.md](docs/benchmarks.fr.md).
Aucun changement d'API publique (cargo-semver-checks : 208/208 checks).
Les différences de comportement restent cantonnées aux entrées
incohérentes (documentées en doc-comments) ; graphes valides inchangés.

### Documentation
- *(benchmarks)* Impact perfs des correctifs de sécurité + mesures follow-up PR #16
- *(roadmap)* Lot C de l'audit marqué résolu (PR #18, issue #15 fermée)
- *(benchmarks)* Mise à jour avec les résultats PR #19 — tous les benchs au niveau ou en dessous de la baseline v0.13.0

Nouveau [docs/benchmarks.fr.md](docs/benchmarks.fr.md) (+ miroir EN)
documentant l'impact perfs des correctifs de sécurité, les récupérations
des follow-ups et les commandes de reproduction.

## [0.14.0] — 2026-12-21

### Ajouté
- *(binder)* Démo interactive zero-install (Binder + Codespaces)

### Corrigé
- *(model)* `has_back_edge` détecte les cycles dans les composantes déconnectées
- *(model)* `meld` donne des ids frais en cas de conflit et préserve le payload
- *(petgraph-compat)* `node_bound` tient compte des ids stables et des trous
- *(model)* Les traversées se terminent sur graphes incohérents (alertes #2, #1/#14)
- *(model)* Plus aucun panic sur ids pendouillards (alertes #7, #10, #11, #12)
- *(shortest_path)* Ignorer les poids orphelins et borner la reconstruction de chemin (alerte #9)

Audit de sécurité (code-scanning GitHub, 14 alertes `ai-scan/*`) : les lots A
et B corrigent 11 alertes — bugs fonctionnels (condition de conflit de `meld`,
contrat `node_bound`, angle mort de `has_back_edge`) et durcissement DoS/panic
sur graphes désérialisés sans validation (boucle de ré-enfilement/OOM des
traversées Kahn, stack overflow de `height`, panics sur ids pendouillards dans
le hashing/`compact_ids`/`backprop`/`sort_children`, arêtes fantômes des poids
orphelins dans `dag_longest_path_weighted`).

**Changements de comportement, uniquement sur entrées invalides/incohérentes**
(graphes valides inchangés ; détails dans les doc-comments) : `meld` donne un
id frais en cas de conflit (aligné sur sa documentation) ; les ordres
topologiques ajoutent les nœuds de cycle en fin pour que chaque nœud
apparaisse exactement une fois ; `compact_ids` supprime les liens pendouillards
et poids orphelins ; `dag_longest_path_weighted` ignore les poids ne
correspondant à aucun lien réel. Les points d'audit restants (lot C) sont
suivis dans le milestone v1 (issues #12–#15).

### Documentation
- *(readme)* Badges Binder/Codespaces remontés dans la ligne du haut
- *(readme)* Ajout du lien miroir de secours BinderHub GESIS
- *(roadmap)* Rafraîchissement EN+FR — dates corrigées, v0.11.1 ajoutée, planned enrichi
- *(changelog+roadmap)* Dates de release alignées sur la convention CET locale
- *(contributing)* Workflow PR en vigueur (était « target state »)
- *(agents)* Outils CI locaux et nouvelles configs d'outillage documentés

### CI
- *(binder)* Image de base précompilée depuis ghcr (plan B timeout mybinder)
- *(binder)* Label OCI source reliant l'image de base au dépôt public
- *(release)* Workflow et config release-plz dry-run

### Divers
- *(manifest)* Suppression du `package.homepage` redondant dans Cargo.toml
- *(changelog)* Config git-cliff et génération du changelog documentées

### Remerciements
- Merci à **@Song-d-s** pour la première contribution externe (PR #8,
  nettoyage du manifest) — fusionnée dans cette release.

## [0.13.0] — 2026-12-20

### Ajouté
- `examples/vault_health.rs` — diagnostic de santé pour vaults markdown
  (Obsidian/Logseq/clin-rs) : notes orphelines, liens cassés avec suggestions
  « did you mean », notes hubs (top-N par degré), backlinks directs et
  transitifs, et un **verdict de contrainte** — quelle contrainte mirt la
  structure de liens du vault satisfait, ou combien de liens un import
  `Graph<Dag>` perdrait silencieusement. La couche graphe pleine fidélité
  est un `StableGraph` petgraph (cycles inclus) : détection de cycles et
  clusters fortement connexes. Rapport texte + sortie `--json`. Nécessite
  la feature `petgraph-compat`.
- `examples/demos/vault.rs` — parser de vault markdown partagé et
  graph-agnostic : wikilinks avec numéros de ligne, strip alias `|` /
  fragment `#`, ignorance des blocs de code fence et du code inline,
  résolution par titre frontmatter + file stem (modèle de résolution clin),
  fallback dernier segment de chemin.

### Modifié
- `examples/vault_import.rs` refactoré sur le parser partagé. Construction
  du graphe inchangée (comptes kept/cyclic identiques sur le vault mirt) ;
  les faux positifs « dangling » venant des blocs de code sont éliminés.
- CI : nouvelle étape `cargo test --examples --all-features` (la sélection
  de cibles par défaut de `cargo test` n'exécute pas les `#[test]` des
  exemples) ; `actions/checkout@v4` → `@v7` et
  `codecov/codecov-action@v5` → `@v7` (élimine les warnings de dépréciation
  Node.js 20).
- Dev-dependencies : `image` restreint à sa feature `png` (les snapshots TUI
  sont uniquement PNG) — retire le crate non maintenu `paste`
  (RUSTSEC-2024-0436) et toute la chaîne AV1 de l'arbre de dev.
- `deny.toml` : documente l'avis informationnel accepté RUSTSEC-2026-0192
  (`ttf-parser` non maintenu, dev-only via `ab_glyph`).

Aucun changement d'API publique dans cette release (exemples, CI et
dev-dependencies uniquement).

## [0.12.0] — 2026-12-20

### Ajouté
- `examples/phylo.rs` — exemple d'arbre phylogénétique avec parser Newick
  minimal. Démontre les requêtes MRCA (Most Recent Common Ancestor), l'analyse
  de clades, la profondeur/distance depuis la racine, les générations
  topologiques, et la détection d'hybridation via `has_diamond()` dans les
  réseaux phylogénétiques (`Graph<Dag>`).
- Phylogénie ajoutée à la documentation des domaines d'application
  (`docs/domaines.md`).

## [0.11.1] — 2026-12-20

### Corrigé
- Les snapshots PNG du TUI étaient entièrement blancs : `Color::Reset`
  était mappé sur blanc pour le premier plan ET l'arrière-plan, produisant
  du texte blanc sur fond blanc invisible. Division en `rgb_bg()`
  (Reset → blanc) et `rgb_fg()` (Reset → quasi-noir). Régénération de
  `docs/assets/tui-tasks.png` et `tui-genealogy.png`
  (66 → 12 618 pixels non-blancs, contenu 191x plus visible).

## [0.11.0] — 2026-12-20

### Ajouté
- **Feature cargo `unchecked`** — saute la validation des contraintes
  (détection cycles/diamants) et les mises à jour incrémentales de closure
  dans `link()`/`link_weighted()` pour des builds plus rapides
  (~0.55 µs/lien vs ~0.7 µs/lien avec validation). Les checks de base
  (existence des nœuds, self-loop, doublon) sont toujours préservés.
  La closure est marquée stale et reconstruite paresseusement à la première
  requête ou via `rebuild_closure()` explicite. À utiliser uniquement avec
  des données de confiance pré-validées.

### Performance
- Benchmarks cross-librairies documentés : build 100x plus lent que petgraph
  (coût de validation), query 4x plus lent (stockage HashMap vs Vec), mémoire
  identique (3.4 MiB). Voir note vault [[46]] pour l'analyse complète.
- Le profiling a révélé que l'écart restant est dû au stockage HashMap,
  pas à la validation — refactor structurel (index dense) identifié comme
  prochaine étape.

## [0.10.0] — 2026-12-20

### Ajouté
- `lexicographical_topological_sort(key)` — tri topologique avec départage par
  fonction clé fournie par l'utilisateur. Équivalent à
  `lexicographical_topological_sort` de networkx. O((V+E) log V).
- `edge_weight_mut(origin, dest)` — accès mutable en place aux poids d'arêtes,
  évitant unlink/relink. Équivalent à `edge_weight_mut` de petgraph.
- `to_graphml()` — export en format GraphML (standard d'échange de graphes XML,
  supporté par Gephi, yEd, Cytoscape).
- `to_node_link_json()` — export en format JSON node-link (style D3.js /
  networkx). JSON généré manuellement pour éviter d'ajouter une dépendance
  de sérialisation.

## [0.9.0] — 2026-12-20

### Ajouté
- `topological_generations()` — nœuds groupés par génération topologique (couche).
  Génération 0 = racines, génération n = nœuds à profondeur n. Équivalent à
  `topological_generations` de networkx / `layers()` de rustworkx. O(V+E).
  Utile pour le rendu par niveaux (TUI, export SVG).
- `to_dot()` — export du graphe en format DOT (Graphviz). Les labels de nœuds
  utilisent la représentation `Debug` du payload, les poids d'arêtes sont inclus
  comme labels. Format standard de debug/visualisation.

### Infrastructure
- Keywords crates.io enrichis : ajout de `petgraph`, `constraints`, `graph-algorithms`.
- Topics GitHub mis à jour : retrait de `french`, ajout de `constraints`, `graph-algorithms`, `petgraph`.
- Description GitHub raccourcie (anglais primaire).

## [0.8.0] — 2026-12-20

### Ajouté
- Module `date` : `DateRange` + `parse_date_flexible` — dates floues style GEDCOM/Grams
  (ABT/BEF/AFT/BET..AND/FROM..TO), helper opt-in sans contrainte.
- Module `entropy` — H(degrés out/in) + entropie normalisée + taux d'entropie de marche aléatoire.
- Exemple `vault_import` — import d'un vault markdown (.md + [[wikilinks]]) en `Graph<Dag>`,
  stats agrégées + export SVG. Inclut le flag `--entropy`.
- Démos métier améliorées — layout SVG en ordre DFS (liens sans croisement), démo plan de tâches
  (DateRooted), snapshots TUI avec vrais glyphes.

### Corrigé
- CI : migration dev-dependency `rusttype` → `ab_glyph` (RUSTSEC-2021-0140, crate non maintenu).

### Documentation
- Ajout de `AGENTS.md` — conventions pour agents IA (workflow push, SemVer strict, nommage branches).
- Ajout de `CHANGELOG.md` / `CHANGELOG.fr.md` — ce fichier, bilingue.
- Ajout de `RELEASING.md` / `RELEASING.fr.md` — documentation du process de release.
- Ajout de `docs/roadmap.md` / `docs/roadmap.fr.md` — feuille de route du projet.
- Ajout de `docs/domaines.md` / `docs/domaines.fr.md` — carte des domaines d'application.
- Ajout de `.github/ISSUE_TEMPLATE/feature_request.md` — template bilingue feature request.
- Documentation entièrement bilingue EN/FR — anglais primaire, français disponible.
- Commentaires du workflow CI (`.github/workflows/ci.yml`) traduits en anglais.
- Mise à jour de `CONTRIBUTING.md` — statut early dev, condition de bascule MR, MSRV, dépendances.

## [0.7.1] — 2026-12-20

### Corrigé
- **Détection de diamant incomplète** dans `validate_new_link` (introduit en 0.7.0) :
  la condition « ancêtre commun » manquait le cas où le diamant a pour sommet
  l'origine du lien. Trouvé par property test (2000 opérations aléatoires).
- `has_back_edge` / `has_diamond` / `topological_order` ne panic plus sur un
  graphe incohérent (liens dangling après désérialisation).

### Performance
- Validation de lien : 164 ns → 35,8 µs après correction du check diamant
  (toujours ~28x mieux que le ~1 ms d'avant 0.7.0).

## [0.7.0] — 2026-12-20

### Ajouté
- `remove_node(id)` — suppression d'un nœud et de ses liens incidents, **ids stables**
  (trous conservés), plus `compact_ids()` pour renuméroter en `0..n` à la demande.
- `dag_longest_path` / `dag_longest_path_length` / `dag_longest_path_weighted` —
  plus long chemin du DAG en **O(V+E)** par relaxation topologique, **coûts négatifs admis**.
- `rebuild_closure()` — fermeture transitive incrémentale (`desc`/`anc`) maintenue paresseusement.

### Modifié (breaking)
- `Constraints::check_link` reçoit désormais le graphe **sans** l'arête tentative
  et répond « l'ajouter violerait-il la contrainte ? » (checks de reachabilité locaux,
  plus de clone par lien).

### Performance
- `validate_new_link` : ~1 ms → **164 ns** (−99,9 %)
- Build + ops DAG n=1000 : 665 ms → **39–57 ms**

## [0.6.0] — 2026-12-16

### Modifié (breaking)
- `Graph` gagne un 4ᵉ paramètre de type `Ix: IndexType` (défaut `i64` ;
  le code existant `Graph` / `Graph<Dag>` est inchangé).
- Nouveau module `index` : `IndexType` implémenté pour `u16, u32, u64, usize, i16, i32, i64`.
- `Node`, `NodeData`, `LinkError`, `SubtreeDiff`, `ShortestPaths` génériques sur `Ix`.

## [0.5.2] — 2026-12-15

### Documentation
- Le répertoire `docs/` contient désormais la documentation utilisateur complète
  en français, embarquée dans le package crates.io.

## [0.5.1] — 2026-12-15

### Documentation
- README bilingue à jour sur crates.io (badges, comparatif petgraph, exemple généalogie).

## [0.5.0] — 2026-12-15

### Modifié (breaking)
- La règle « date node cannot be unrooted » n'est plus codée en dur — les contraintes
  par défaut `Multitree`/`Dag` sont désormais **purement structurelles**.
  Opt-in via `Graph<DateRooted<Multitree>>`.
- `Constraints::check_link` reçoit désormais les extrémités du lien tentative.

## [0.4.0] — 2026-12-15

### Ajouté
- `Graph<C = Multitree, N = Node, E = ()>` : payload de nœud générique (`NodeData`)
  et poids d'arêtes génériques.
- `link_weighted` / `edge_weight` / `unlink` ; poids préservés par
  `filter`/`induced_subtree`/`transitive_reduction`.
- `shortest_path` : `dijkstra` + `astar`.
- `dominators` : `immediate_dominators` / `dominator_chain` / `dominates`.
- Feature `petgraph-compat` : traits `visit` de petgraph sur `&Graph`.

### Modifié (breaking)
- `Constraints::check_link` générique en `N`/`E`.

## [0.3.0] — 2026-12-15

### Modifié (breaking)
- `Graph::nodes` est désormais privé ; utiliser l'accesseur en lecture seule `nodes()`.

### Ajouté
- `#[non_exhaustive]` sur `LinkError`, `Status`, `SortMode`.
- `#[must_use]` sur les requêtes pures ; `filter(impl Fn)` ; `PartialEq/Eq` pour `Graph`.
- `[lints]` dans Cargo.toml (missing_docs, unsafe_code=forbid, clippy unwrap_used=deny).

## [0.2.0] — 2026-12-14

### Ajouté
- `Graph<C: Constraints = Multitree>` : multitree strict par défaut, `Graph<Dag>`
  pour les graphes acycliques généraux.
- `lowest_common_ancestors` (pluriel) pour tout DAG ; LCA singulier réservé au strict.
- Générateur `random_dag`.

## [0.1.0] — 2026-12-14

### Ajouté
- Extraction depuis grit-rs : multitree strict (pas de cycles, pas de diamants).
- `model.rs` + 16 fonctions + `random.rs` + `date.rs` + `sort.rs`.
- Première publication sur crates.io.

[0.12.0]: https://github.com/Ciriol/mirt/releases/tag/v0.12.0
[0.11.1]: https://github.com/Ciriol/mirt/releases/tag/v0.11.1
[0.11.0]: https://github.com/Ciriol/mirt/releases/tag/v0.11.0
[0.10.0]: https://github.com/Ciriol/mirt/releases/tag/v0.10.0
[0.9.0]: https://github.com/Ciriol/mirt/releases/tag/v0.9.0
[0.8.0]: https://github.com/Ciriol/mirt/releases/tag/v0.8.0
[0.7.1]: https://github.com/Ciriol/mirt/releases/tag/v0.7.1
[0.7.0]: https://github.com/Ciriol/mirt/releases/tag/v0.7.0
[0.6.0]: https://github.com/Ciriol/mirt/releases/tag/v0.6.0
[0.5.2]: https://github.com/Ciriol/mirt/releases/tag/v0.5.2
[0.5.1]: https://github.com/Ciriol/mirt/releases/tag/v0.5.1
[0.5.0]: https://github.com/Ciriol/mirt/releases/tag/v0.5.0
[0.4.0]: https://github.com/Ciriol/mirt/releases/tag/v0.4.0
[0.3.0]: https://github.com/Ciriol/mirt/releases/tag/v0.3.0
[0.2.0]: https://github.com/Ciriol/mirt/releases/tag/v0.2.0
[0.1.0]: https://github.com/Ciriol/mirt/releases/tag/v0.1.0
