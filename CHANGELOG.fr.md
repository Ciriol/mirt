# Changelog

Tous les changements notables de mirt-core sont documentés dans ce fichier.

Le format est basé sur [Keep a Changelog](https://keepachangelog.com/fr/1.0.0/),
et ce projet adhère au [Semantic Versioning](https://semver.org/lang/fr/).

🇬🇧 [English version](CHANGELOG.md)

## [Unreleased]

### Ajouté

### Modifié

### Corrigé

## [0.19.0] — 2026-12-31

### Ajouté
- *(tests)* Élargir l’oracle de la forme canonique exacte : les 65 536 graphes
  à 4 nœuds avec chaque assignation de deux labels, 24 graphes déterministes
  à 5/6 nœuds avec six renumérotations chacun, quatre fixtures
  multi-composantes, et des vérifications de complétude/unicité des
  permutations en force brute jusqu’à 6 nœuds. La cible d’intégration
  `canonical_form` complète reste autour de 4 s en debug.

### Modifié
- *(model)* **BREAKING (pre-1.0) :** `Graph::update_payload` prend désormais
  la signature `update_payload(id, deep_clone, update)` et n’exige plus
  `N: Clone`. Le callback `deep_clone` fourni par l’appelant doit renvoyer un
  candidat indépendant ; un `Clone` superficiel de payloads contenant
  `Rc<RefCell<_>>`, `Rc<Cell<_>>` ou `Arc<Mutex<_>>` ne satisfait pas le
  contrat d’atomicité. Les appelants dont l’implémentation de `Clone` est
  réellement profonde peuvent passer `Clone::clone`. Passer un callback
  superficiel reste une violation du contrat ; l’indépendance n’est pas
  vérifiable par le système de types. Cette évolution rend explicite la
  précondition de copie profonde au lieu de la déduire de `N: Clone`, et
  remplace le contrat décrit dans `[0.18.0]`. Les tests de
  régression couvrent les rejets d’identité et de validation, les paniques
  pendant la mise à jour et la validation, les ids inconnus et les payloads
  non `Clone`.

### Corrigé

- *(model)* **Fix MAJEUR — les ids de nœuds dupliqués du format wire serde
  sont désormais refusés** (revue mainteneur 2026-12-31) : la désérialisation
  dérivée de `HashMap` pour `GraphWire.nodes` gardait silencieusement le
  dernier payload sur une clé JSON dupliquée, si bien que `try_add_node` ne
  voyait jamais le doublon et que le contrat documenté « duplicate id refusé »
  était violé pour `Deserialize` et `deserialize_validated`. Le
  désérialiseur wire refuse désormais tout id dupliqué immédiatement
  (`ValidationError::DuplicateId`) avant reconstruction ; le format wire est
  inchangé. Tests de régression sur les deux API.

## [0.18.0] — 2026-12-31

### Ajouté
- *(model)* `Graph::deserialize_validated(deserializer)` — helper de
  désérialisation optionnel et rétrocompatible pour `C: GlobalConstraints`.
  Il réutilise la reconstruction serde v2 existante par nœud et par lien,
  puis appelle `validate_global()` (contrôles structurels et
  `C::check_global`) et convertit les échecs avec
  `serde::de::Error::custom`. L'implémentation `Deserialize` existante
  conserve sa borne `C: Constraints`. Des tests d'intégration publics couvrent
  une règle globale personnalisée, la compatibilité avec les contraintes sans
  `GlobalConstraints` et le round-trip d'un graphe valide.
- *(model)* **BREAKING (pre-1.0, API non publiée) :** `Graph::update_payload(id, update)`
  — mutation du payload **atomique et validée globalement** sur un candidat privé (`N: Clone`,
  `C: GlobalConstraints`). Les changements d’identité et les violations de
  contraintes renvoient `PayloadUpdateError` en laissant nœuds, adjacence,
  poids et closure incrémentale strictement inchangés ; un id inconnu renvoie
  `PayloadUpdateError::NodeNotFound` sans exécuter la closure. Les éditions
  acceptées préservent la closure et `label_hash` continue d’affecter
  `wl_fingerprint` (les labels font partie de la représentation colorée, donc
  aussi la `canonical_form` exacte). Les hooks `NodeData` sont désormais explicitement documentés
  comme déterministes et sans effet de bord partagé entre payloads. Le nouveau
  hook `GlobalConstraints::check_payload_update`
  utilise par défaut `validate_global` complet pour les contraintes externes ;
  les contraintes intégrées exploitent le certificat de validité d’une closure
  fraîche, avec validation complète si elle est périmée. Bench Criterion
  intra-run (2026-12-31, 100 échantillons) : édition + `validate_new_link` en
  **21,46 µs contre 192,79 µs** pour `get_mut` (**~9,0× plus rapide**).
  6 tests unitaires + 9 tests d’intégration publics.
- *(model)* `Graph::children(id)` / `Graph::parents(id)` — accesseurs publics
  en lecture seule de l'adjacence (chantier A2, note vault 126), qui remplacent
  les `Node::children()` / `Node::parents()` / `PayloadNode` au niveau payload.
  Slice vide pour un id inconnu, ne panique jamais.
- *(branding)* Identité visuelle originale : logos vectoriels principal et
  inversé, palette CSS fonctionnelle de sept couleurs, emblème végétal Gorgone inspiré
  de *Paramuricea clavata* avec deux accents propres à l’espèce, guides
  bilingues et carte GitHub de 1280×640. Les assets autonomes sont couverts par
  des tests de portabilité et de contraste WCAG.
- *(tests)* **Sonde anti-dérive : accord des deux détecteurs de diamants
  délibérément distincts (note vault 125)** — nouveau module de tests
  `lot_diamond_agree_tests` (`src/model.rs`, ajouts de tests purs) qui
  épingle l'accord entre `link_creates_diamond` (par lien, intersection
  d'ensembles anc×desc, utilisé par `Multitree::check_link`) et
  `find_diamond` (global, DFS 3 couleurs ancré racines, utilisé par
  `check_global` / `check_invariants`), qu'aucun test ne pinait
  auparavant : une correction appliquée à l'un sans l'autre (dérive)
  passerait inaperçue. `diamond_detectors_agree_on_seeded_multitrees`
  sonde 2760 paires candidates sur 24 graphes `random_multitree` seedés
  (sans diamant par construction, précondition assertée ; ajouts
  acycliques uniquement — domaine de contrat de `check_link`, cycle
  checké avant le diamant), et
  `diamond_detectors_agree_on_classic_fixtures` épingle des fixtures
  construites à la main (chaîne/arbre/chaînes disjointes + exclusion
  documentée des candidats cycliques). Changement test-only ; produit par
  un pipeline batch 2 agents (écriture + vérification readonly), puis
  étendu sur arbitrage mainteneur (2026-12-29) : une variante closure
  fraîche (`diamond_detectors_agree_on_seeded_multitrees_fresh_closure`,
  après `try_rebuild_closure()`) épingle désormais aussi le **chemin
  closure fraîche** de `link_creates_diamond` — le fast path de
  production après rebuild explicite — closes la limite documentée à la
  livraison, et une borne basse sur le compte de paires sondées
  (`>= 2000`) garde contre un effondrement silencieux de couverture.
- *(tests)* **Sondes anti-dérive Axe 2 (note vault 124)** —
  `try_transitive_reduction_first_witness_deterministic`
  (`tests/p1_fallible_variants.rs`) épingle le déterminisme du premier
  témoin `MissingWeight` de `try_transitive_reduction` avec plusieurs
  liens weightless (miroir de `try_filter_error_witness_is_deterministic`),
  et `union_inline_copy_normalizes_key_id_mismatch` (`src/model.rs`,
  `lot_b_regression_tests`) épingle la normalisation clé/id (`set_id`
  depuis la clé de map) de la boucle de copie délibérément inline
  d'`union`. Changements test-only ; produits par un pipeline batch
  2 agents (écriture + vérification readonly incluant une revérification
  des contrats path_to/dag_longest_path : aucune confusion trouvée).
- *(tests)* **Tests de contrat anti-dérive pour les paires délibérément
  distinctes (note vault 124, Axe 1)** — `filter_defaults_weight_on_weightless_kept_link`,
  `transitive_reduction_defaults_weight_on_weightless_kept_edge` et
  `infallible_defaults_vs_fallible_refuses_same_input` dans
  `tests/p1_fallible_variants.rs` épinglent le côté **infaillible** de la
  dette P1 (note 106) : sur entrée incohérente, les variantes infaillibles
  conservent le lien weightless et defaultent son poids à `E::default()`,
  tandis que les variantes fail-closed refusent avec `MissingWeight`. Seul
  le côté fail-closed était pinné auparavant ; toute refactor future
  unifiant les comportements fait désormais échouer ces tests. Produits par
  un pipeline batch 2 agents (écriture + vérification readonly
  indépendante), diff revu et tests rejoués par l'orchestrateur.
- *(examples)* `examples/bench_topological_order.rs` — bench de référence
  pour `Graph::topological_order` (shapes `antichain`/`chain`/`random`,
  checksum `acc` sensible à l'ordre, aperçu `first5` de l'émission et
  auto-vérification `valid` de la validité topologique), utilisé pour les
  mesures avant/après du correctif min-heap de Kahn.
- *(model)* `classify_raw_structure(nodes, links)` — équivalent public sur
  entrée brute de `Graph::classify_constraints()`, avec classification
  déterministe Multitree/Dag/Cyclic et témoins. Le classifieur est tolérant
  (extrémités non déclarées ajoutées et doublons dédupliqués) ;
  `GraphBuilder` reste l'API de construction fail-closed.
- *(conversion)* `from_petgraph`, `to_petgraph`, `project_petgraph`, `IdMap`,
  `Projection`, `BoundaryEdge` et `ConversionError` (feature
  `petgraph-compat`) — conversions fail-closed d'un `petgraph::Graph` possédé
  dans les deux sens et projections induites avec mapping bidirectionnel des
  IDs et rapport des arêtes frontières. Les IDs du payload définissent les IDs
  mirt et les poids sont préservés ; les arêtes parallèles internes et les
  liens d'adjacence sans poids sont refusés au lieu d'être silencieusement
  perdus. `petgraph::StableGraph` n'est pas couvert par cette première API.
- *(petgraph-compat)* `Graph::try_undirected()` + `UndirectedError` — vue non
  orientée fail-closed basée sur l'`UndirectedAdaptor` de petgraph. La
  validation exige des ids compacts `0..n`, des adjacences/backlinks et poids
  cohérents, et un graphe non orienté simple (sans boucles, doublons ni paires
  réciproques) avant tout algorithme. Bridges, biparti/cycles, matching
  glouton et maximum, DSATUR, arbres couvrants Kruskal/Prim et points
  d'articulation sont testés différentiellement contre des références
  petgraph `Undirected` natives, incluant les 64 graphes simples à quatre
  nœuds sous deux modes de poids et des cas seedés déterministes à cinq/six
  nœuds. Un benchmark Criterion (`benches/undirected.rs`) mesure le coût de
  validation.
- *(petgraph-compat)* `Graph::try_undirected_compacted()` +
  `CompactedUndirected` — pendant de commodité de `try_undirected()` pour les
  ids stables à trous (par ex. après `remove_node`) : clone le graphe,
  renumérote la copie densément en `0..n` (`try_compact_ids()` strict,
  entrée incohérente refusée plutôt que perdue), exécute la même validation
  fail-closed et retourne la copie possédée plus les maps d'ids
  bidirectionnelles (`view()`, `to_original()`, `to_compact()`, `id_map()`,
  `compacted_graph()`). Le graphe original n'est pas modifié et les témoins
  d'erreur restent dans l'espace d'ids d'origine. Testé différentiellement
  sur une fixture à trous contre une référence `Undirected` native, plus les
  témoins de refus, les ids génériques, les poids `Clone` non-`Copy` et les
  entrées compactes/vides.
- *(model)* **`try_filter` / `try_transitive_reduction` — variantes
  fail-closed** (plan P1, MR P1-3 `agent/feat-p1-fallible-variants`) :
  contreparties faillibles des `filter` / `transitive_reduction`
  infaillibles, dont le comportement de défaut sur entrée incohérente
  était une dette documentée du balayage borné de la MR 1. Un lien conservé
  sans entrée de poids retourne `LinkError::MissingWeight { origin,
  destination }` et une ré-application refusée propage son `LinkError`
  (`Cycle`, `NodeNotFound`, …) au lieu d'inventer `E::default()` ou
d'ignorer l'erreur. Nœuds et enfants sont ré-appliqués dans l'ordre trié,
  donc le premier témoin d'erreur est déterministe. Les signatures
  infaillibles sont inchangées (contrat documenté) ; les variantes try_
  n'ajoutent aucune borne `C: GlobalConstraints` et ne remplacent pas
  `validate_global` (les contrôles structurels restent son rôle). Tests :
  `tests/p1_fallible_variants.rs` (probes via le bypass public `get_mut`)
  plus des tests unitaires crate-internes (fixtures cycle pondéré et
  enfant dangling, vérification du témoin déterministe).
- *(model)* **`Graph::try_add_node` — insertion validée** (P1 chantier A1,
  `agent/refactor-p1a-node-hardening`, plan note 116) : refuse un **id
  dupliqué** (nouveau `ValidationError::DuplicateId`) et un payload à
  **adjacence préremplie** (`ValidationError::UnexpectedAdjacency`, de la
  MR 1), en laissant le graphe strictement inchangé en cas d'erreur ; en cas
  de succès, délègue à `add_node` (invalidation de closure incluse). Nouveaux
  getters en lecture `Node::parents()` / `Node::children()` (les champs sont
  désormais privés — voir Modifié). *(Remplacé par le chantier A2 ci-dessous :
  le payload ne porte plus d'adjacence, le refus `UnexpectedAdjacency` est
  donc vacuous — documenté dans `src/model.rs` — et les getters
  `Node::parents()`/`Node::children()` ont été supprimés ; l'adjacence se lit
  via `Graph::parents(id)`/`Graph::children(id)`.)*
- *(tests)* **Lot 2 testgen (C3+C4, note 119)** — 13 nouveaux tests : cas
  limites de `natural_cmp` dans `src/sort.rs` (runs de chiffres longs comparés
  comme chaînes — pas de débordement au-delà de `u64::MAX`, nombres avant
  texte à toute position de chunk, chiffres non ASCII traités comme texte,
  runs de texte sensibles à la casse, variantes de zéros initiaux),
  couverture des dominateurs dans `src/dominators.rs` (racine absente, racine
  isolée, composante isolée complète, racines multiples partageant un enfant,
  remontée profonde d'`intersect_dom` avec arête raccourcie depuis la racine),
  et tests d'intégration du `sort_children` public dans `tests/model.rs`
  (`SortMode::Id` / `Name` / `Status`).
- *(model)* **`PayloadNode<T, Ix = i64>`** (issue #82, point 1) — wrapper de
  nœud générique qui stocke `id` et le payload utilisateur `T`, et implémente
  `NodeData<Ix>` : un payload custom n'a donc pas besoin d'un impl `NodeData`
  écrit à la main. Accesseurs du payload : `payload()`,
  `payload_mut()`, `into_payload()`, plus `Deref`/`DerefMut` vers `T` ;
  l'adjacence n'est modifiée que via les opérations de lien
  validées `Graph::link`/`unlink` (même règle que `Node`). Defaults documentés :
  `is_date_node()` vaut `false` (un payload générique n'est jamais un nœud
  date — utiliser le `Node` du domaine avec `DateRooted` quand les nœuds date
  comptent) et `label_hash` reste structure-only. Tests unitaires dans
  `src/model.rs` (`payload_node_tests`), test d'intégration public dans
  `tests/generic_payload.rs` (`payload_node_wrapper_end_to_end`).
  *(Le chantier A2 ci-dessous a déplacé l'adjacence de tous les payloads vers
  `Graph::adj` : une révision antérieure de cette entrée décrivait
  `PayloadNode` comme stockant l'adjacence `parents`/`children` en interne et
  comme laissant `Node`/`Graph` inchangés — plus vrai aujourd'hui ;
  `PayloadNode` ne stocke plus que `id` + payload.)*
- *(date)* **`date::scale` — zoom sémantique sur les dates (PoC, additif,
  derrière la feature `dates`)** — nouveaux `Scale` (Nano…MegaYear) et `Stamp`
  (`Day` / `Instant` / `Deep`) portant la précision déclarée en métadonnée :
  `Stamp::parse` infère l'échelle (`2026`, `2026-W03`, `2026-01-15`,
  `...T14:30:45.123`, `65 Ma`, modificateurs GEDCOM), `project(scale)`
  expand vers une échelle plus grossière en range (n'invente jamais de
  précision plus fine), `format_at` affiche au zoom choisi, `PartialOrd`
  ordonne par borne inférieure dans une variante (cross-variantes
  incomparables). Deep time en années avant 1950 (BP/ka/Ma), hors
  `time::Date` (±9999 ans). Aucun changement de comportement existant ;
  10 tests unitaires.

- *(ci)* **Garde-fou testwash anti test-washing** (PR #127, testwash v0.21.0
  épinglé par SHA + `verify-provenance`) : job CI sur le diff de chaque PR,
  guard `TESTWASH` du kit batch et hook prek ; bloque les tests affaiblis,
  skippés ou supprimés et le tampering CI. Les migrations revues sont
  enregistrées en append-only dans le ratchet `.testwash-baseline.json`
  (toute *nouvelle* faiblesse reste bloquée).
- *(ci)* **Durcissement outillage dépôt & secrets** — standard de hooks
  prek (remplaçant lefthook), scan de secrets betterleaks en CI/pre-commit,
  clés API chiffrées sops dans `load_api_key` du kit batch (parsées, plus
  sourcées), durcissement du kit batch : gardes d'isolation multi-agents,
  codes de sortie globaux, scan de fuite de clé, guide de replay hors-ligne
  + `doctor`.
- *(examples)* **Démos de cas d'usage réels** — `examples/ga_lineage.rs`
  (lignée d'algorithme génétique en `Dag`, PR #106) et
  `examples/loop_export.rs` (boucles indépendantes vers un cluster, PR #107),
  avec revue croisée.

### Modifié
- *(model)* **BREAKING (pre-1.0) : formes canoniques complètes et APIs WL
  explicites** — `canonical_hash_fast` est supprimé. Les anciens calculs WL
  sont renommés `wl_fingerprint` et `wl_fingerprint_fast`, explicitement non
  canoniques. Les nouvelles méthodes `canonical_form` /
  `canonical_form_with_limit` retournent `Result<CanonicalForm, CanonicalError>`
  pour les graphes orientés non pondérés (`E = ()`) colorés par
  `NodeData::label_hash`, par individualisation-raffinement. `canonical_hash` /
  `canonical_hash_with_limit` retournent `Result<u64, _>` sur cette forme ;
  comparer les formes pour l'égalité exacte de la représentation, car les
  `u64` et labels hashés peuvent collisionner et les valeurs ne sont pas
  stables entre toolchains. Le budget de travail par défaut (100 M d'unités
  comptant états de recherche, entrées de signatures de raffinement,
  comparaisons de transpositions et cellules de forme — pas seulement les
  états) et le plafond de 2048 nœuds (`MAX_CANONICAL_NODES`, rejeté avant
  toute allocation dense) bornent les pires cas exponentiels et l'épuisement
  mémoire sans fallback WL silencieux. Les composantes faiblement connexes
  sont canonisées indépendamment et leurs formes triées ; la plus petite
  cellule de couleur non-singleton est individualisée en premier — décisions
  invariantes par renumérotation. `CanonicalError::StateLimitExceeded` est
  renommé `WorkLimitExceeded` et `DEFAULT_CANONICAL_STATE_LIMIT` devient
  `DEFAULT_CANONICAL_WORK_LIMIT`. Appelants, tests et
  benchmarks sont migrés ; C8 et 2×C4 sont distingués par `CanonicalForm`,
  tandis que le canari WL demeure. Cette entrée supplante les anciennes
  entrées Unreleased `canonical_hash*` ci-dessous ; signatures publiques et
  valeurs de hash cassent volontairement.
- *(model)* `Graph::get_mut` est désormais `#[deprecated]` (non-breaking) :
  utiliser `Graph::update_payload`, qui préserve la closure incrémentale.
  `get_mut` conserve son invalidation conservative (`closure_valid = false`)
  et reste disponible ; sites d'appel internes, tests et exemples migrés
  vers `update_payload`.
- *(model)* **BREAKING (pre-1.0, autorisé par la tâche batch `wl-bidir-impl`,
  2026-12-29) : `canonical_hash` / `canonical_hash_fast` utilisent désormais
  un 1-WL bidirectionnel** — le raffinement de couleurs hashe, à chaque round,
  la couleur du nœud avec les **couleurs triées de ses parents et de ses
  enfants** (`next[v] = H(color[v], parents, enfants)`), au lieu des seuls
  enfants. `canonical_hash` itère au plus `n` rounds (n = nombre de nœuds, break
  défensif sur fixpoint conservé) ; `canonical_hash_fast` fait exactement
  2 rounds et ne réutilise plus `bottom_up_labels` (les deux partagent le
  nouveau helper privé `wl_bidir_colors`). **Toutes les valeurs de hash
  renvoyées par ces deux fonctions changent** (breaking pre-1.0) ;
  `dfs_sequence_hash` et `bottom_up_labels` sont inchangés. Motivation (audit
  2026-12-29) : le raffinement « enfants-seulement » n'était pas adéquat —
  contre-exemple à n=4 (`{1→3, 2→3, nœud 4 isolé}` vs `{1→4, 2→3}`, même hash,
  non isomorphes : multisets d'in-degrés [0,0,0,2] vs [0,0,1,1]) et 70
  collisions à n≤6 par énumération exhaustive ; le WL bidirectionnel donne
  0 collision à n≤6 avec l'invariance sous renumérotation des ids préservée
  (validé par énumération exhaustive, noms identiques = pire cas). Limite WL-1
  documentée : aucun WL-1 n'est adéquat en général — la paire biregulière n=8
  (C8 alterné vs 2×C4 alterné) collisionne pour tout WL-1 ; épinglée comme
  test canari dans `tests/hash_wl.rs`, avec le test de régression n=4 et le
  test d'invariance par renumérotation. Rustdoc des deux fonctions mise à jour
  en conséquence : l'affirmation « WL-1 adéquat sur les multitarbres » et la
  référence arXiv:2208.04216 ont été retirées de `canonical_hash` (ce papier
  porte sur l'apprentissage par requêtes de chemins, non supportif) ;
  référence désormais Weisfeiler & Lehman 1968.
- *(model)* **BREAKING — l'adjacence quitte le payload pour `Graph`**
  (chantier A2, note vault 126) : les listes `parents`/`children` sortent de
  `Node` et `PayloadNode` (champs et méthodes inhérentes `parents()`/
  `children()`/`is_root()`/`is_leaf()` supprimés) et vivent dans le nouveau
  champ privé `Graph::adj: HashMap<Ix, Adj>` à invariant dense (une entrée par
  nœud). Le trait `NodeData` est réduit à `{ id, set_id, is_date_node,
  label_hash }` — les payloads custom n'implémentent plus de mutateurs
  d'adjacence. Lire l'adjacence avec les nouveaux accesseurs publics
  `Graph::children(id)` / `Graph::parents(id)` (slice vide pour id inconnu,
  ne panique jamais). La méthode inhérente `Node::is_date_node()` est
  supprimée — le hook `NodeData::is_date_node` est inchangé. `get_mut` ne
  retourne plus que le payload (invalidation conservative de la closure
  inchangée ; low-level documenté jusqu'au chantier A3 `update_payload`).
  Les tests à fixtures incohérentes ont été déplacés de `tests/` vers des
  modules `#[cfg(test)]` crate-internes utilisant le bypass `adj_mut_raw`
  (arbitrage #5).
- *(model)* **BREAKING — format serde v2** (chantier A2, note vault 126) :
  l'ancien format dérivé (adjacence dans les payloads + map de poids à clés
  tuple, rejetée par serde_json) est remplacé par `nodes` (id → payload, triés
  par id) + `links` (enregistrements `{origin, dest, weight}` triés par
  `(origin, dest)`) — sortie déterministe. `Deserialize` est **fail-closed** :
  le graphe est reconstruit par les chemins validés (`try_add_node` +
  `link_weighted`), donc toute entrée incohérente (id dupliqué, lien vers id
  inconnu, cycle, diamant sous `Multitree`, id payload ≠ clé de map) est
  refusée avec une erreur structurée, et la closure incrémentale reste
  **dormante** après import (appeler `try_rebuild_closure` explicitement ;
  les maps ne portent que les entrées vides par nœud insérées par `add_node`).
  `Serialize` est fail-closed aussi : un lien sans entrée de poids (graphe
  incohérent) échoue avec `MissingWeight` au lieu d'être silencieusement perdu.
- *(validation)* `ValidationError::UnexpectedAdjacency` est conservé (compat
  enum `#[non_exhaustive]`) mais devient **vacuitaire** : les payloads ne
  peuvent plus porter d'adjacence, aucun chemin de code ne le retourne
  (chantier A2, note vault 126, arbitrage #3).
- *(model)* **MR-6c élargi (note 119 G3) : boucles de rebuild des opérations
  d'ensembles mutualisées** — `union`/`intersection`/`difference` partagent
  désormais les helpers privés `copy_ids_into` (corps de copie de nœuds,
  byte-for-byte identique dans `intersection`/`difference` ; `union` garde sa
  boucle inline — elle itère `other` dans une base `self.clone()`) et
  `reapply_edges_fail_closed` (queue de ré-application triée fail-closed
  partagée par les trois ; `union` passe `weights_source = other` et mappe
  l'erreur dans `UnionError::InvalidLink` à son site d'appel). Les boucles de
  SÉLECTION d'arêtes restent inline (elles encodent la sémantique d'ensemble).
  Comportement inchangé ; deux nouveaux tests de non-régression
  (`copy_ids_into_normalizes_key_and_skips_missing`,
  `reapply_edges_fail_closed_sorts_before_first_error`). Avec MR-6c strict,
  le finding G3 est désormais entièrement couvert hors boucles délibérément
  distinctes (`meld`/`duplicate_subtree` mutations en place, `compact_ids`
  renumérotation).
- *(model)* **`lowest_common_ancestor` déterministe : LCA d'id le plus petit**
  (note plan 2026-12-29, LCA multi-racines). Les chemins uniques ne sont garantis
  qu'entre nœuds *comparables* ; avec plusieurs racines (les forêts sont des
  multitrees valides), deux nœuds peuvent avoir plusieurs ancêtres communs
  minimaux incomparables — dans `1→3, 1→4, 2→3, 2→4`, 1 et 2 sont tous deux des
  LCA de 3 et 4. Le singulier renvoyait auparavant le premier LCA trouvé par le
  BFS ascendant (dépendant de l'ordre d'insertion des liens) ; il renvoie
  désormais le **LCA d'id le plus petit** via un BFS par niveaux (tous les LCA
  sont à la même profondeur), cohérent avec
  `lowest_common_ancestors(a, b).first()`. Pas de changement de perf mesurable
  (`lowest_common_ancestor (n=1000)` : 17,06 µs → 17,13 µs, −1 %). Utilisez
  `lowest_common_ancestors` (pluriel) pour l'ensemble. Nouveaux tests de
  régression : `tests/lca_multi_root.rs`.
- *(model)* **MR-6c (note 119 G3) : boucles de rebuild de sous-graphe
  mutualisées** — la boucle de copie de nœuds byte-for-byte identique de
  `filter`/`try_filter` et `transitive_reduction`/`try_transitive_reduction`
  est désormais partagée via les helpers privés `copy_nodes_into` /
  `copy_all_nodes_into`, et le check de redondance de la réduction
  transitive via `edge_is_redundant`. Les boucles de re-liaison restent
  volontairement inline (commenté à chaque site d'appel) : elles diffèrent
  par l'ordre d'itération (HashMap vs trié, pour un premier témoin d'erreur
  déterministe) et par la politique d'erreur/poids (ignorée + repli
  `E::default()` vs fail-closed `MissingWeight`). Comportement inchangé ;
  nouveau test de non-régression
  `edge_is_redundant_diamond_and_missing_origin`. Les boucles de rebuild de
  `union`/`intersection`/`difference` sont hors périmètre de cette MR
  (suite ultérieure).
- *(ci)* **Matrice de tests à features cochées** — nouveau job
  `test / checked features` qui exécute `cargo test` + examples avec
  `dates,node-link-json,graphml,petgraph-compat` **sans** `unchecked` :
  les suites `tests/io.rs`, `tests/graphml.rs`, `tests/model.rs`,
  `tests/petgraph_compat.rs` et `tests/undirected.rs`, exclues par `cfg` sous
  `--all-features` ; avant cette matrice, les suites préexistantes ne
  tournaient dans **aucun** job CI. Une garde `cargo nextest list` fait
  échouer le job si l'une de ces suites ne liste silencieusement zéro test.
  Le job coché exécute aussi Clippy sur toutes les cibles pour linter ces
  suites cfg-gatées (`--all-features` active `unchecked` et les exclut). Le
  job stable `test` exécute en plus `cargo test` en features par défaut et la
  doc sous les deux configurations ; le job
  MSRV exécute aussi la configuration cochée ; la couverture (nextest +
  llvm-cov) est désormais mesurée sur les features cochées au lieu de
  `--all-features` (`io.rs` passe d'un 0 % biaisé à ~82 % de lignes).
- *(petgraph-compat)* **Ordre déterministe des itérateurs** — tous les
  itérateurs exposés sur `&Graph` (`node_identifiers`, `node_references`,
  `edge_references`, `neighbors`, `neighbors_directed`, `edges`,
  `edges_directed`) produisent désormais leurs éléments dans un ordre trié
  canonique (id de nœud croissant, `(source, target)` lexicographique, id
  enfant/parent/cible/source croissant selon l'itérateur) au lieu de l'ordre
  brut des `HashMap`/de l'insertion. Cela corrige un résultat de
  `greedy_matching` intermittent vide, reproduit sur v0.17.0 (ordre
  d'itération visitant les puits d'abord). **Changement de comportement** :
  le code qui s'appuyait sur un ordre d'itération particulier ne doit plus
  le faire — l'ordre est désormais spécifié et testé. Les résultats des
  algorithmes orientés (toposort, SCC, dominators, plus courts chemins)
  sont inchangés.
- *(petgraph-compat)* **Périmètre documentaire resserré** — les algorithmes
  à sémantique non orientée (`bridges`, `greedy_matching`,
  `maximum_matching`, `is_bipartite_undirected`, `is_cyclic_undirected`,
  `dsatur_coloring`, `min_spanning_tree*`, `articulation_points`) sont
  retirés de la table « vérifiés fonctionnels » de `docs/petgraph-compat.fr.md`
  (et `.md`) : `IntoNeighbors` ne fournit que les voisins sortants, ils ne
  voient donc pas une vraie projection non orientée sur `&Graph`. Ils restent
  non supportés sur `&Graph` direct ; la nouvelle vue
  `Graph::try_undirected()` ci-dessus est leur point d'entrée vérifié.

- *(model)* **BREAKING — closure fail-closed** (plan P0, MR 2
  `agent/fix-p0-closure-integrity`) : `Graph::rebuild_closure()` est remplacée
  par `Graph::try_rebuild_closure() -> Result<(), ValidationError>` (requiert
  `C: GlobalConstraints`) : le graphe est validé d'abord et la closure n'est
  marquée fraîche qu'après un succès complet — un graphe incohérent ne reçoit
  jamais une closure fraîche (ou partielle). **`add_node` et `get_mut`
  invalident désormais la closure incrémentale** (conservativement, même pour
  une mutation `get_mut` limitée au payload) : une closure fraîche ne peut
  plus rester autoritaire sur un graphe désynchronisé — cela corrige le défaut
  P0 reproduit où `link()` acceptait un cycle après un bypass `get_mut` (et le
  sur-refus symétrique après un remplacement `add_node`). Les requêtes
  basculent sur la reachabilité BFS à la volée tant que la closure est
  périmée. `GraphBuilder::build_with_closure` migre vers la reconstruction
  fail-closed (sans double validation). Docs de sécurité mises à jour :
  `validate_global` + `try_rebuild_closure` remplacent la recommandation
  `check_invariants` seul, et l'affirmation générale « no panic » est nuancée
  (chemins audités uniquement ; `get_mut` reste un bypass low-level documenté,
  P1). **Migration** : remplacer `g.rebuild_closure()` par
  `g.try_rebuild_closure()?` (ou `.unwrap()`/`.expect()` dans les tests et
  benches). *Note SemVer : vérification différée à la publication (décision
  mainteneur 2026-12-27 — pas de release prévue avant l'apparition d'un
  utilisateur externe) ; le step semver CI tourne en `continue-on-error`
  jusqu'à là.*
- *(date)* **BREAKING — helpers d'horodatage fail-closed** (plan P0, MR 3
  `agent/fix-p0-date-rng`) : `ts_to_local(ts)` retourne désormais
  `Result<OffsetDateTime, DateError>` et `format_ts_local(ts)` retourne
  `Result<String, DateError>` (feature `dates`). Un timestamp hors plage
  (ex. `i64::MIN`/`i64::MAX`) est refusé avec le nouveau
  `DateError::InvalidTimestamp { timestamp, source }` au lieu de retomber
  silencieusement sur l'heure courante, et un échec de formatage retourne
  `DateError::Format { source }` au lieu d'une chaîne vide. `DateError`
  est `#[non_exhaustive]` et expose les erreurs `time` sous-jacentes via
  `source()`. **Migration** : gérer le `Result` (`?` dans les contextes
  faillibles, `.unwrap()`/`.expect()` dans les tests et démos).
  `format_date`, `local_offset`, `today` et `day_bounds` sont inchangés ;
  leurs fallbacks UTC sont audités et tracés en dette P1. *Note SemVer :
  même différé que la MR 2 (décision mainteneur 2026-12-27) — vérification
  à la publication ; prochain release depuis master = 0.18.0.*
- *(api)* **BREAKING — marqueurs de contrat `#[non_exhaustive]`** (plan P1,
  MR P1-1 `agent/chore-p1-non-exhaustive`) : `BuildOp`, `ConstraintClass`,
  `AutoImport`, `RoutedImport` et `ModularityError` sont désormais
  `#[non_exhaustive]` — les derniers enums publics sans le marqueur (audit :
  tous les autres en portaient déjà). Le code utilisateur qui matche ces
  enums de façon exhaustive doit ajouter un bras wildcard ; la construction
  des variantes est inchangée. `DateError` est aussi re-exporté à la racine
  (`mirt_core::DateError`, feature `dates`), uniformément avec les autres
  types d'erreur. Un match de test interne migré (bras wildcard dans
  `tests/model.rs`). *Note SemVer : même différé que MR 2/MR 3 — vérification
  à la publication ; monte dans le train 0.18.0 ouvert (pas de release
  planifiée avant l'apparition d'un utilisateur externe).*
- *(date)* **BREAKING — fallbacks UTC rendus fail-closed** (plan P1, MR P1-2
  `agent/fix-p1-date-fallbacks`) : `local_offset()`, `today()`,
  `day_bounds()` et `format_date()` retournent désormais
  `Result<_, DateError>` (feature `dates`), rejoignant
  `ts_to_local`/`format_ts_local` (MR 3). Nouvelle variante
  `DateError::LocalOffsetUnavailable { source }` qui signale les hôtes où
  l'OS ne peut pas fournir l'offset UTC local, au lieu de retomber
  silencieusement sur UTC ; `format_date` signale `DateError::Format` au
  lieu d'une chaîne vide. `Node::is_completed_on_date` retourne
  `Result<bool, DateError>` (une date non parsable donne toujours
  `Ok(false)`, inchangé) et `model::today()` retourne
  `Result<String, DateError>`. `now_timestamp()` reste infaillible (UTC).
  Le défaut était latent (ne se déclenchant que sur les hôtes sans
  information d'offset local) ; tests de caractérisation des chemins Ok
  dans `tests/p1_date_fallbacks.rs`. *Note SemVer : même différé — monte
  dans le train 0.18.0 ouvert.*
- *(model)* **BREAKING — champs d'adjacence de `Node` privés** (P1 chantier
  A1, `agent/refactor-p1a-node-hardening`, plan note 116) : `Node.parents`
  et `Node.children` ne sont plus des champs publics — les lire avec les
  nouveaux getters `parents()` / `children()` *(supprimés par le chantier A2
  ci-dessous : adjacence déplacée dans `Graph::adj`, lue via
  `Graph::parents(id)`/`Graph::children(id)`)* ; les écritures structurelles
  passent par les opérations de lien validées (ou les mutators du trait
  `NodeData`, qui restent le bypass low-level documenté jusqu'au chantier A2
  qui déplacera l'adjacence dans `Graph`). Les littéraux `Node { .. }` hors
  du crate ne compilent plus : utiliser `Node::new` plus les champs domaine
  publics (`name`, `alias`, `created`, `completed`, `id`). `get_mut` est
  déprécié au niveau doc (suppression ou restriction annoncée au chantier
  A2) et `add_node` reste le chemin low-level documenté, pointant désormais
  vers `try_add_node` pour l'insertion validée. Sites d'appel in-repo
  migrés (tests, exemples, benches — réécritures mécaniques getters /
  mutators du trait, sémantique préservée).
- *(ci)* **Actions GitHub épinglées par SHA de commit (supply-chain, C1)** —
  tous les `uses:` de `.github/workflows/` (ci, release-dry-run,
  binder-base ; tooling l'était déjà) référencent désormais un SHA de
  commit complet avec la version en commentaire, et
  `binder/Dockerfile.base` épingle `rust:slim-bookworm` par digest
  multi-arch. Tags et branches ne flottent plus : mettre à jour une action
  est désormais un bump de SHA délibéré (politique documentée dans
  l'en-tête de ci.yml).
- *(ci)* **Path-filtering par job + concurrence (MR-7b)** — sur une PR,
  les quatre jobs CI ne tournent que si des fichiers susceptibles
  d'affecter le build ont changé (nouveau job `changes` avec
  `dorny/paths-filter` épinglé par SHA) ; les push sur master exécutent
  toujours la matrice complète, et un filtre en échec laisse les jobs
  tourner (fail-closed). Filtrage au niveau job (`if:`) uniquement —
  jamais de `paths-ignore` au niveau workflow tant que les quatre checks
  sont requis par le ruleset « Main Protected » (un job skippé rend un
  check « skipped », qui compte vert). `concurrency` cancel-in-progress
  sur les PR dans ci + tooling.
- *(ci)* **Dependabot pour les GitHub Actions** — `.github/dependabot.yml`
  (hebdo, lundi 09:00 Europe/Paris) ouvre des PR automatiques de bump des
  actions épinglées par SHA : les épinglages C1 ne figent plus les versions.
- *(refactor)* **MR-6a : boucles BFS mutualisées (note 119, G2)** — nouveau
  module privé `src/traversal.rs` avec deux helpers `pub(crate)` :
  `bfs_reachable_set` (remplace les boucles de collecte inline identiques de
  `descendant_ids`, `ancestor_ids` et `try_rebuild_closure`) et
  `bfs_distances` (remplace les boucles de distances inline identiques de
  `ancestor_distances` et des références naive de test dans `centrality.rs`).
  Aucun changement de comportement : même contrat d'ids pendants, mêmes
  sorties ; les boucles à sémantique distincte (`reachable` early-exit sur
  chemin chaud, `lowest_common_ancestor`, `accumulate_from` de Brandes,
  `compact_ids` multi-start ordonné, DFS 3-couleurs) restent inline avec
  commentaires explicatifs. 3 nouveaux tests dont le contrat d'ids pendants.
- *(docs)* **Processus de release aligné sur la pratique (git-cliff)** — la
  section curée `[Unreleased]` est renommée en `[X.Y.Z] — date` à la release
  (squelette neuf inséré au-dessus pour le cycle suivant) et miroitée
  manuellement dans CHANGELOG.fr.md ; `git cliff --unreleased` sert de
  contre-vérification. RELEASING.md et le commentaire d'en-tête de
  cliff.toml le disent désormais explicitement : ne pas utiliser
  `git cliff --prepend` tant qu'un `[Unreleased]` curé existe (la section
  générée se placerait au-dessus, laissant une section zombie — démontré
  le 2026-12-29 sur une copie /tmp).
- *(refactor)* **MR-6b : constructions Kahn mutualisées (note 119, G1)** —
  `src/traversal.rs` gagne `indeg_map` (remplace la construction d'indegree
  dupliquée verbatim dans `topological_order`, `depth`,
  `topological_generations` et `lexicographical_topological_sort`) et
  `depth_map` (remplace la boucle Kahn des plus longs chemins dupliquée
  verbatim dans `depth` et `topological_generations`). Aucun changement de
  comportement : même ordre d'itération (`nodes().keys()`), mêmes sorties ;
  les variantes à sémantique distincte (`all_topological_sorts` indegree
  parents existants uniquement, `backprop` Kahn inverse) restent inline
  avec commentaires. 2 nouveaux tests. Observation signalée pour un
  arbitrage séparé : `topological_order` départage les ex-aequo par id
  *décroissant* (tri ascendant + `pop()` en fin), alors que sa doc dit
  « ascending id » — préexistant, non modifié ici.
- *(ci)* **Durcissement supply-chain (P0, triage lot 20 agents 2026-12-29)** —
  `id-token: write` n'est plus accordé au niveau **workflow** dans
  `.github/workflows/ci.yml` : il est scopé au seul job `quality` qui en a
  besoin (upload Codecov tokenless via codecov-action v7), le code de PR
  exécuté dans les autres jobs ne reçoit plus de token OIDC. Les permissions
  workflow sont désormais en lecture seule (`contents: read`,
  `pull-requests: read`).
- *(binder)* L'image de base Binder est désormais épinglée **par digest**
  (`ghcr.io/ciriol/mirt-binder-base:latest@sha256:571a0c97c1086fc476a3f6aa9432112d1d8017a8dfe4ee9df8203abbc84e0b88`,
  P0 triage lot 20 agents 2026-12-29) et non plus par le seul tag mutable
  `:latest` ; le commentaire du Dockerfile documente comment rafraîchir le
  digest.
- *(docs)* `AGENTS.md` documente désormais l'exception délibérée à « tout
  doit passer » : `cargo semver-checks check-release` est différé au moment de
  la release (tourne en CI avec `continue-on-error: true`, décision
  mainteneur 2026-12-27, breaking changes pre-1.0 intentionnels). Cela résout
  la dérive entre AGENTS.md et `.github/workflows/ci.yml` signalée par
  l'audit du lot 20 (P0) sans changer le comportement de la CI.
- *(interne, P6 dédup — audit-generalization lot 20, constat MAJEUR 15)* —
  **Cœurs algorithmiques dupliqués mutualisés, comportement inchangé (aucun
  changement d'API publique)** —
  - `src/shortest_path.rs` : les trois variantes de plus long chemin DAG
    (`dag_longest_path`, `dag_longest_path_length`,
    `dag_longest_path_weighted`) partagent les helpers privés `dag_relax`
    (relaxation sur `topological_order`, coût d'arête en `Option<f64>` pour
    sauter fail-closed les coûts non finis / ids dangling / poids
    manquants), `dag_longest_end` (sélection déterministe de l'extrémité :
    id croissant, `total_cmp`, plus petit id en cas d'égalité) et
    `dag_reconstruct` (remontée bornée des prédécesseurs) ; la boucle tas de
    Dijkstra/A* est partagée via `best_first_search` avec une fermeture
    `priority(node, dist)`.
  - `src/traversal.rs` : nouveaux cœurs privés `kahn_order<K: Ord>` (squelette
    Kahn + tas min partagé par `topological_order` et
    `lexicographical_topological_sort`) et `dfs3` (DFS itératif 3-couleurs
    générique avec callbacks `on_back_edge` / `on_black_revisit` /
    `on_finish`, partagé par `find_cycle`, `find_diamond` et le DFS post-ordre
    de `dominators::immediate_dominators`).
  - `src/model.rs` : la règle de diamant est extraite dans le helper nommé
    `disjoint_ancestors_diamond`, partagé par `classify_structure` et
    `link_creates_diamond`.
  - Contrats épinglés par des tests unitaires de caractérisation
    (`p6_pin_*` dans `src/model.rs` et `src/traversal.rs`) ; les 364 tests
    passent sans modification.
- *(model)* **BREAKING (pre-1.0, arbitré maintainer 2026-12-29, bibliothèque
  à utilisateur unique) : `is_date_name` reconnaît désormais toutes les
  échelles de dates** — années nues (`2026`), semaines ISO (`2026-W03`),
  instants (`2026-01-15T14:30[:45[.123]]`) et deep time (`65 Ma`, `12000 BP`,
  `12 ka`) en plus du strict `YYYY-MM-DD`. En conséquence
  `Node::is_date_node`, `validate_node_name` (noms de format date réservés)
  et `validate_date_node_name` acceptent ces formes : un nœud nommé « 2026 »
  est désormais un nœud date et `DateRooted` rejette les liens vers lui.
  Toujours implémenté sans la crate `time` (invariant de parité entre
  features) ; l'existence de la semaine ISO 53 est calculée à la main
  (algorithme de Sakamoto). Les noms à modificateurs GEDCOM (`ABT 1900`) ne
  sont pas reconnus (formes d'échelle uniquement). Différence de borne
  connue : `9999-W52` est accepté comme forme mais `date::scale::Stamp::parse`
  le refuse (dimanche en an 10000, hors plage `time::Date`). Dépend de
  `date::scale` (MR #136).

### Corrigé
- *(perf)* **Chantier A3 lot 1 — les chemins de validation récupèrent le
  coût d'indirection de l'adjacence A2** (note vault 126, arbitrage
  mainteneur 2026-12-30 « cache local des slices », sans breaking) :
  `check_invariants`, les closures `dfs3` mutualisées de
  `find_cycle`/`find_diamond`, `validate_coherence` et la collecte de liens
  de `try_undirected` lient/itèrent désormais les entrées de `Graph::adj`
  directement (invariant dense : clés adj == ids de nœuds) au lieu de payer
  un `HashMap::get` par nœud/visite via `children()`/`parents()`. Changement
  interne uniquement — nouvel accesseur `pub(crate)` en lecture seule
  `adj_entries()`, aucune modification d'API publique. Bench A/B vs master
  HEAD `6234e5e` en **protocole alterné** (A/B/A/B même session, 3 rounds ×
  2 arbres, protocole du lot `a2-perf-avant`) : `check_invariants (n=1000)`
  **−18 à −23 %** (constant sur les 3 rounds ; HEAD 2148/2224/2251 µs vs
  corrigé 1754/1758/1737 µs), `try_undirected validation` **−13 à −15 %**
  (constant sur 3 rounds et 3 tailles n=100/1000/5000). Contrôles neutres
  (`validate_new_link` +0,6 %). Note (vault 126, suite 18.15) : les
  comparaisons mono-passage à des moments différents ne sont pas fiables
  pour les benches longs — toute claim perf utilise désormais le protocole
  alterné ; les dettes algos A3-2 (transitive_reduction, canonical_hash)
  ne s'y sont **pas reproduites** et ont été closes sans changement de code.
- *(io)* **Durcissement fail-closed des lecteurs dans `src/io.rs` (rapport
  de revue review-io, 4 constats MAJEUR)** — plus aucune perte silencieuse
  de données sur entrée hostile :
  - les ids node-link JSON qui ne tiennent pas dans `Ix` sont rejetés avec
    la nouvelle variante `NodeLinkError::IdOutOfRange { file_id }` (les deux
    enums étant `#[non_exhaustive]`, ajout mineur rétrocompatible) au lieu
    d'être importés silencieusement sous un id saturé par `from_usize` —
    vérifié sur les ids de nœuds et les endpoints de liens, dans
    `from_node_link_json` comme sur les chemins de classification de
    `auto_from_node_link_json` / `routed_from_node_link_json` (branche
    petgraph incluse) ;
  - les documents GraphML déclarant plus de nœuds que `Ix` ne peut en
    représenter sont rejetés avec la nouvelle variante
    `GraphMlError::IdSpaceExhausted { declared }` au lieu de remplacer
    silencieusement des nœuds une fois l'espace d'ids séquentiels saturé
    (`add_node` remplace) — vérifié dans `from_graphml` et sur les chemins
    classification/petgraph de `auto_from_graphml` / `routed_from_graphml` ;
  - un `<node>` imbriqué est rejeté avec `GraphMlError::Xml` au lieu de
    perdre silencieusement le nœud externe ;
  - `edgedefault` est désormais vérifié sur les deux formes `<graph>` et
    `<graph/>`, après trim des espaces, et toute valeur autre que
    `"directed"` est rejetée (`undirected` quelle que soit la casse avec
    `GraphMlError::UndirectedGraph`, les autres valeurs avec
    `GraphMlError::Xml`) au lieu d'importer silencieusement un document
    non orienté comme dirigé.
  8 nouveaux tests d'intégration (`tests/io.rs`, `tests/graphml.rs`) ; le
  groupe criterion `serialization` ne montre aucune régression sur les
  lecteurs.
- *(entropy)* **`random_walk_entropy_rate` — deux résultats faux corrigés**
  (revue lot 20, constats P2 sur `src/entropy.rs`) : (1) l'itération de
  puissance ne convergeait pas sur les chaînes périodiques (période 2), le
  taux oscillait selon la parité de `iterations` (graphe bowtie : 0.333/0.667
  au lieu des 0.5 bit stationnaires) — π est désormais calculée sur la chaîne
  *paresseuse* `π ← 0.15·π + 0.85·π·P`, apériodique et de mêmes distributions
  stationnaires que `P`, le taux étant toujours évalué sur le `P` original ;
  (2) un id enfant pendant (bypass low-level `get_mut` + `add_child`) rendait
  la ligne de transition sous-stochastique, π perdait de la masse à chaque
  tour et le taux s'effondrait à 0.0 — le lien pendant est désormais ignoré et
  la ligne renormalisée sur les enfants existants (symétrique des parents
  pendants ignorés par `in_degree_entropy`), avec repli sur self-loop quand un
  nœud n'a aucun enfant existant. Contrat rustdoc mis à jour (itération
  paresseuse, sémantique des pendants, complexité). Nouveaux tests de
  régression dans `src/entropy.rs` : bowtie converge vers 0.5 bit quelle que
  soit la parité de `iterations`, bowtie + enfant pendant reste à 0.5 bit,
  self-loop de repli quand tous les enfants sont pendants. Comportement sur
  graphes cohérents (vide/singleton/étoile/chemin) inchangé (≈ 0). Aucun
  changement d'API.
- *(model)* **panic dans le chemin de Dilworth (`max_antichain` /
  `min_chain_cover`) sur graphe incohérent corrigé** (revue lot 20, constat
  P3 n°1, prouvé par une sonde en échec avant le fix) : `dilworth_matching`
  indexait `pos[&d]` sur chaque id descendant, mais `descendant_ids` inclut
  les ids pendants (contrat de `bfs_reachable_set`) tandis que `pos` ne
  contient que les ids réels du graphe — atteignable depuis l'API publique
  via le bypass documenté `get_mut().add_child(99)` ou une désérialisation
  non validée (panic « no entry found for key »). Les ids descendants sont
  désormais résolus par `filter_map(pos.get)` : les ids pendants sont ignorés
  comme partout ailleurs, aucun panic, et le résultat est identique à celui
  du sous-graphe cohérent. Sondes de non-régression
  `probe_dilworth_dangling_descendant_never_panics` /
  `probe_dilworth_coherent_graph_preserved` (`tests/p0_algo_panics.rs`) et
  `max_antichain_ignores_dangling_descendants` (`tests/model.rs`) ; rustdoc
  de `dilworth_matching`, `max_antichain` et `min_chain_cover` mise à jour.
- *(builder)* **rejet de `GraphBuilder::add_node` rendu atomique** (revue
  lot 20, constat P3 n°2, prouvé par un test en échec avant le fix) : l'id
  était inséré dans `seen_ids` **avant** `check_fresh_payload` et non retiré
  sur le chemin d'erreur, donc après un payload rejeté le builder refusait
  à tort toute déclaration ultérieure du même id (`DuplicateNodeId` sur un
  id jamais journalisé). Le payload est désormais validé en premier, ce qui
  préserve l'invariant « `seen_ids` reflète les `AddNode` journalisés » sur
  les chemins d'erreur ; la détection de doublon reste fail-fast. Test de
  non-régression `add_node_rejected_payload_does_not_consume_the_id`
  (`tests/builder.rs`) ; rustdoc d'`add_node` mise à jour.
- *(centrality, community)* **`harmonic_centrality` bit-reproductible et
  témoin `UnknownNodes` déterministe** (lot P5, revue 2026-12-29 — deux
  constats MAJEUR) : deux résultats dépendaient encore de l'ordre
  d'itération randomisé des HashMap. `harmonic_centrality` sommait les termes
  `1/d` en itérant la `HashMap` renvoyée par `ancestor_distances` —
  l'addition flottante n'étant pas associative, l'arrondi variait au bit
  près d'un appel à l'autre dans le même processus (505 snapshots bit-à-bit
  distincts sur 20 000 appels sur la fixture de repro pré-fix) ; la somme
  est désormais accumulée par id de nœud croissant (`all_ids()` est trié),
  documenté dans la rustdoc. `ModularityError::UnknownNodes` collectait son
  `Vec` en itérant la `HashMap` de partition de l'appelant — l'ordre du
  témoin variait selon les processus (40 ordres distincts sur 40 runs
  pré-fix) ; il est désormais trié croissant (`sort_unstable()`,
  `Ix: IndexType: Ord`) et la doc de la variante énonce la garantie. Aucun
  changement de comportement sur les graphes cohérents au-delà de
  l'arrondi / l'ordre de témoin désormais déterministe. Sondes :
  `tests/p0_determinism.rs` — `probe_d4_harmonic_centrality_bit_reproducible`
  (20 000 appels) et `probe_d5_unknown_nodes_witness_sorted_deterministic`
  (8 ids inconnus, 40 runs) échouent sur le code non corrigé et passent
  après le fix ; bench `harmonic_centrality (n=1000 multitree)` ajouté dans
  `benches/bench.rs` (baseline `fix-cc-p5-base`, pas de régression > 5 %).
- *(model)* **`topological_order` — tie-break aligné sur le contrat documenté
  + complexité pire cas corrigée** (pipeline batch perf, note 119) : la
  frontière de Kahn était re-triée (`sort_unstable()`) à chaque itération puis
  émise avec `pop()` (plus grand id d'abord) — les égalités étaient départagées
  par id **décroissant** alors que la rustdoc promettait « ties broken by
  ascending id », et le re-tri à chaque tour rendait les graphes larges en
  O(V² log V) au lieu du O(V + E) documenté. La frontière est désormais un
  min-heap `BinaryHeap<Reverse<Ix>>` : égalités départagées par id croissant
  (conforme à la doc) et O((V + E) log V) ; la mention de complexité de la
  rustdoc a été ajustée en conséquence. Mesures avec le nouveau bench de
  référence (release, reps=5) : antichain n=4000 4,38 ms → 0,84 ms (×5,2,
  scaling redevenu linéaire), chain inchangé (checksum d'ordre bit-identique),
  `valid=true` partout. Nouveau test de non-régression
  `topological_order_ties_broken_by_ascending_id` (racines {1,2} + enfant 3 →
  `[1, 2, 3]`, comparé sans tri préalable).
- *(model)* **collision d'ids frais dans `meld` / `duplicate_subtree` —
  perte silencieuse de nœuds corrigée** (note de backlog 119, finding F8,
  prouvé par probes phase-0) : les ids frais étaient calculés via
  `to_usize`/`from_usize` — `to_usize` **wrappe** les ids négatifs
  (`-1i64 as usize` = `usize::MAX`) et `from_usize` **sature** au max du
  type, donc (a) dès qu'un id négatif est présent, tous les ids frais
  collapsent sur la même valeur `Ix::MAX`, et (b) avec `max_id == Ix::MAX`
  (même avec des ids strictement positifs), `max + 1` sature et retombe sur
  l'id max existant. L'insertion brute de nœud étant un `HashMap::insert`
  inconditionnel, un id frais en collision **remplaçait silencieusement le
  nœud existant** : perte de données avec `Ok(())` retourné (payloads
  écrasés, nœuds perdus), `SelfLoop` quand un lien remappé tombait sur
  lui-même, ou panic « add with overflow » en debug pour
  `duplicate_subtree`. Les ids frais sont désormais alloués en **espace
  Ix** (max sur `Ix: Ord`, puis successeurs croissants), strictement
  au-dessus de tous les ids présents — le contrat documenté « max id + 1,
  … » et l'affectation D2 par id croissant sont inchangés pour toutes les
  entrées qui fonctionnaient déjà. Quand aucun id au-dessus du max
  n'existe (`max == Ix::MAX`) ou n'est calculable (max ≥ 0 non
  représentable en `usize`, cibles 32-bit exotiques), l'opération échoue
  fail-closed avec la nouvelle variante `LinkError::IdSpaceExhausted {
  max_id }` (additive sur l'enum `#[non_exhaustive]`) et le graphe est
  laissé inchangé. Probes phase-0 : `tests/p0_meld_fresh_ids.rs` — 7/7 en
  échec sur le code non corrigé (4× `Ok` silencieux avec perte de
  nœud/payload, 1× panic overflow debug, 2× `SelfLoop`), 8/8 vertes après
  le fix (dont 1 probe de préservation verte avant et après).
  `duplicate_subtree` présentait la même classe de défaut et est corrigé
  dans la même MR (extension de scope, comme `random_dag` en MR-3).
- *(shortest_path, model, community)* **témoins et sommes déterministes**
  (note de backlog 119, findings D1+D2+D3) : trois résultats dépendaient de
  l'ordre d'itération randomisé des HashMap. `dag_longest_path` /
  `dag_longest_path_weighted` choisissaient le nœud terminal via
  `dist.iter().max_by(total_cmp)` — en cas d'égalité de coût, le chemin
  témoin variait selon le processus ; ils itèrent désormais les candidats par
  id croissant et le **plus petit id gagne l'égalité** (contrat documenté),
  avec `total_cmp` qui garde les coûts NaN déterministes.
  `dag_longest_path_length` accumulait le max par fold avec `>=`, dépendant
  de l'ordre dès qu'un coût NaN apparaît — désormais `total_cmp`. `meld`
  assignait les ids frais aux nœuds en conflit en itérant `other.nodes()` —
  l'affectation id↔nœud variait selon le processus ; les nœuds sont désormais
  traités par id original croissant (documenté). `modularity` accumulait la
  somme flottante dans l'ordre HashMap des communautés — l'addition
  flottante n'étant pas associative, l'arrondi variait (4 arrondis distincts
  observés sur 40 runs pré-fix) ; la somme est désormais accumulée par id de
  communauté croissant (documenté). Probes phase-0 :
  `tests/p0_determinism.rs` — 5/5 probes de non-déterminisme échouaient sur
  le code non corrigé (2 témoins de chemin distincts sur 30 runs, 2 issues
  NaN distinctes, 2 affectations d'ids frais distinctes, 4 arrondis de
  modularity distincts sur 40 runs), 8/8 vertes et stables après le fix ;
  3 probes de préservation (max unique, meld sans conflit, modularity
  triviale) passent avant et après. Note : en lisant `meld`, un problème
  lié de représentabilité des ids a été observé dans le calcul de
  `next_fresh` (`to_usize` wrappe sur ids négatifs — classe F5) ; enregistré
  comme finding candidat F8 dans la note 119, hors scope de cette MR.
- *(lint, model, sort)* **`expect_used = "deny"` — plus aucun `expect()` hors
  code de dev** (note de backlog 119, finding F7 — le trou de lint laissé par
  `unwrap_used = "deny"`) : `[lints.clippy]` interdit désormais
  `clippy::expect_used` à l'échelle de la crate. Les 4 sites `expect()` en
  production sont convertis en équivalents sans panic, invariants documentés
  — **aucun changement de comportement sur les chemins atteignables** :
  `Graph::link_weighted` attendait `origin`/`dest` dans la map de nœuds sur
  des `get_mut` dont l'existence est déjà garantie par le check `NodeNotFound`
  en tête de fonction (toujours effectué, même avec `unchecked`) — désormais
  des `let-else` retournant cette même erreur en défense en profondeur
  inatteignable ; `natural_cmp` (sort) attendait un premier caractère sur la
  sortie de `split_chunks`, qui n'émet jamais de chunk vide (transitions à
  indices de caractères strictement croissants + garde `start < s.len()`) —
  désormais `is_some_and`, avec de nouveaux tests unitaires qui figent la
  sémantique d'ordonnancement et l'invariant « jamais de chunk vide » (au
  passage, ça ferme le gap « sort.rs sans tests unitaires », C3, pour ce
  module). Le code de dev (modules de test, `tests/`, benches, examples)
  porte des `allow(clippy::expect_used)` explicites, sur le modèle de
  `unwrap_used`. Record phase-0 : avec `-W clippy::expect_used`, le code non
  corrigé déclenchait **140 fois** (4 en production `src/`, le reste en code
  de dev) ; après le fix, clippy ×3 configs est propre avec le lint denied,
  et un positive control (retrait temporaire de l'allow d'un fichier de test)
  fait échouer clippy sur le `expect` de ce fichier — le lint mord vraiment.
- *(random)* **génération aléatoire fail-closed** (note de backlog 119,
  finding F6, preuve capturée par le lot de revue batch 1) : les ids
  générés sont `1..=n` via `Ix::from_usize` qui **sature**, donc un `n`
  au-delà de l'espace d'adressage de `Ix` collapsait silencieusement des
  nœuds distincts sur l'id max (`add_node` remplace les doublons) pendant
  que la boucle de génération O(n²) hangait effectivement — observé à
  97,6 % CPU pendant ≥ 8 min sur `random_multitree::<u16>(70_000, 0.5, 42)`.
  Les `p` invalides étaient aussi acceptés silencieusement (NaN → graphe
  sans arêtes, `p <= 0` → aucun lien, `p >= 1` → toutes les paires
  tentées). Nouvelle API fail-closed : `try_random_multitree` /
  `try_random_dag` valident `n` contre l'espace d'adressage de `Ix` et `p`
  contre une valeur finie strictement dans ]0, 1[ **avant** toute
  génération, et retournent le nouveau `RandomGenError`
  (`NodeCountExceedsIndexSpace { n, max_id }` /
  `InvalidProbability { p }`). **Changement de comportement** : les
  wrappers infaillibles `random_multitree` / `random_dag` (signatures
  inchangées) paniquent désormais avec un message lisible sur paramètres
  invalides au lieu de hanger ou de retourner de faux graphes — utiliser
  les variantes `try_` pour traiter l'erreur. `random_dag` partageait
  exactement la même classe de bug (même `from_usize` saturant, même
  boucle O(n²)) et est corrigé dans la même MR. La génération reste en
  O(n²) : prévue pour tests, fuzzing et démos, garder `n` modeste. Probes
  phase-0 : `tests/p0_random_failclosed.rs` — 4/5 probes échouaient sur le
  code non corrigé (2 HANG détectés par watchdog sur `random_multitree` et
  `random_dag` en `u16` n=70 000, 2 acceptations silencieuses avec les
  listes de witnesses `(p, arêtes)` complètes dont NaN → 0 arête), 8/8
  vertes après le fix.
- *(petgraph-compat, conversion, index)* **ids de nœuds fail-closed**
  (note de backlog 119, finding F5, arbitrage de conception « validateur +
  fail-fast ») : un id signé négatif **wrappait** à l'élargissement
  (`-5i64 as usize` est énorme), donc `NodeIndexable::node_bound()` renvoyait
  une borne énorme et `to_index()` un index énorme — les algorithmes petgraph
  **indexés par nœud** (`tarjan_scc`, `is_cyclic_undirected`, `bellman_ford`,
  `spfa`, `johnson`, `min_spanning_tree`, matchings, …) paniquaient au fond de
  petgraph avec une erreur d'allocation/bounds opaque, atteignable via l'API
  publique (`add_node(Node::new(-5, …))` puis
  `petgraph::algo::tarjan_scc(&g)`). L'impl `NodeIndexable` **échoue désormais
  immédiatement avec un message lisible** sur les ids non représentables (le
  trait n'a pas de canal d'erreur : violation de contrat documentée, pas une
  erreur récupérable), et `node_bound` panique lisiblement quand
  `max_id + 1` déborde `usize`. Nouvelle API publique pour traiter la
  violation sans paniquer : `Graph::check_petgraph_node_ids()` +
  `PetgraphNodeIdError` (feature `petgraph-compat`, witness déterministe :
  premier id fautif en ordre croissant) et le prédicat fourni
  `IndexType::is_representable_as_index()` (round-trip `usize` :
  `from_usize(to_usize(self)) == self` ; les ids négatifs wrappent, les ids
  trop grands pour la plateforme tronquent). **Changement de comportement** :
  `from_petgraph` / `project_petgraph` rejettent désormais les ids de payload
  non représentables comme index de nœud petgraph (nouvelle variante
  `ConversionError::PetgraphNodeId`) — tout graphe produit par le chemin de
  conversion satisfait le contrat d'indexation ; seules les nœuds gardés sont
  vérifiés dans les projections. `to_petgraph` est inchangé (indices petgraph
  denses, ids mirt uniquement dans les payloads/`IdMap` : immunisé par
  construction, désormais documenté). Les algorithmes qui n'appellent jamais
  `node_bound`/`to_index` (`kosaraju_scc`, `toposort`, `dijkstra`,
  `has_path_connecting`, …) continuent de fonctionner sur tous les ids.
  Probes phase-0 : `tests/p0_petgraph_node_ids.rs` — 3 probes échouaient sur
  le code non corrigé (« capacity overflow » opaque dans l'allocateur de
  petgraph ; `node_bound()` renvoyait silencieusement 18446744073709551612),
  10/10 vertes après le fix.
- *(entropy, shortest_path)* **algos fail-closed** (note de backlog 119,
  findings F3+F4, MR-2, trouvés par le lot de revue batch 1) :
  `Graph::in_degree_entropy` ne fait plus underflower `usize` (panic en debug /
  résultat faux en release) quand des ids de parents pendants — constructibles
  via les mutators publics `NodeData::add_parent` + `Graph::get_mut` — gonflent
  la map des degrés entrants au-delà du nombre de nœuds ; les parents pendants
  sont désormais ignorés (ce ne sont pas des nœuds), ce qui corrige aussi la
  sémantique de l'histogramme. `ShortestPaths::path_to` ne boucle plus
  indéfiniment sur une map `pred` cyclique (champs publics) : la marche est
  bornée par `dist.len()` pas et retourne `None` sur cycle détecté. Probes
  phase-0 : `tests/p0_algo_panics.rs` — F3 paniquait à `src/entropy.rs:63` et
  F4 hangait (watchdog 5 s) sur le code non corrigé ; 4/4 vertes après le fix.
- *(date)* **panics fail-closed** (note de backlog 119, findings F1+F2, trouvés
  par le lot de revue batch 1) : `ts_to_local` / `format_ts_local` ne paniquent
  plus quand la date-heure locale déborde après application de l'offset UTC
  (ex. 9999-12-31 23:59:59 UTC avec offset positif → an 10000 local) — nouvelle
  variante additive `DateError::LocalDateTimeOutOfRange` (`checked_to_offset`
  au lieu de `to_offset` qui panique) ; `day_bounds` ne panique plus sur
  `date` / `offset_hours` extrêmes (débordement de construction de durée ou
  d'addition) — nouvelle variante additive `DateError::DayBoundsOutOfRange`
  (arithmétique vérifiée), propagée par `Node::is_completed_on_date`.
  Probes phase-0 : `tests/p0_date_panics.rs` — 3 probes en échec avec panics
  réels sur le code non corrigé (`src/date.rs:99` / `:125`), 5/5 vertes après.
- *(validation)* **P0 — validation bidirectionnelle des poids** (plan
  correctif « P0 », MR 1 `agent/fix-p0-weight-integrity`) :
  `validate_global` / `validate_coherence` contrôlent désormais les poids
  dans **les deux sens**. Nouveau `ValidationError::MissingWeight
  { from, to }` — un lien présent dans les listes d'adjacence sans entrée
  dans la table des poids — signalé après le contrôle existant des poids
  orphelins, avec témoin déterministe (arêtes triées, O(E log E), sans
  allocation fonction de `max_id`). **Changement de comportement** : les
  graphes construits via le bypass documenté `get_mut` ou par
  désérialisation brute avec des liens mais sans entrées de poids sont
  désormais **refusés** (auparavant acceptés). À noter : le JSON ne peut
  pas porter de poids du tout (les maps à clés tuple ne sont pas
  désérialisables en JSON) — un import `serde_json` brut avec des liens
  doit les réappliquer via `link_weighted` ; un `Deserialize` validé reste
  une dette P1. Contrats d'erreurs publiques préservés par mapping
  explicite : `ConversionError::MissingWeight` (`to_petgraph`) et
  `UndirectedError::MissingWeight` (`try_undirected` /
  `try_undirected_compacted`, dont la seconde passe devenue redondante a
  été supprimée).
- *(model)* **`meld` / `duplicate_subtree` préservent les poids** — les
  liens sont collectés triés avec leurs poids clonés **avant** la
  transaction puis réappliqués via `link_weighted` (auparavant `tx.link`
  remplaçait chaque poids par `E::default()` : un poids de 42 ressortait à
  0). Un lien sans poids du graphe source est refusé avec le nouveau
  `LinkError::MissingWeight { origin, destination }` (témoin dans l'espace
  d'ids source, déterministe) ; l'opération reste atomique (original
  strictement inchangé en cas d'erreur). `duplicate_subtree` lit
  adjacence et poids dans le graphe original plutôt que dans le sous-graphe
  induit, et seule la **nouvelle arête de greffe** porte `E::default()`
  (documenté). `duplicate_subtree` avec une source inconnue retourne
  `LinkError::NodeNotFound` au lieu de paniquer sur une map d'ids vide.
- *(model)* **`unlink` ne panique plus** — extrémités inconnues :
  `LinkError::NodeNotFound` ; lien absent : `LinkError::NotFound` ; les
  `.expect("origin/dest in graph")` qui paniquaient sur des graphes
  incohérents (ex. adjacence dangling créée via `get_mut`) ont disparu.
  Suppression du poids et invalidation de closure sur le chemin normal
  préservées.
- *(builder/transaction/io)* **Contrat de payload à l'insertion** — nouveau
  `ValidationError::UnexpectedAdjacency { id }` : un payload présenté à
  l'insertion doit porter son propre id et **aucune** adjacence préremplie
  (l'adjacence se construit uniquement via les opérations de lien
  validées). Appliqué par `GraphBuilder::add_node` (`BuildError::Validation`
  avec l'index de l'opération), `GraphTransaction::add_node` (nouveau
  `TxError::InvalidNode`), `from_node_link_json` (nouveau
  `NodeLinkError::InvalidPayload`) et `from_graphml` (nouveau
  `GraphMlError::InvalidPayload`). Aucune nouvelle borne
  `C: GlobalConstraints` sur les readers ; `Graph::add_node` reste un
  chemin low-level documenté (dette P1).
- *(model)* **Balayage borné des transformations voisines** — `union`,
  `intersection`, `difference` et `contract_nodes` énumèrent désormais les
  liens depuis l'adjacence (source de vérité) et refusent un lien sans
  poids avec `LinkError::MissingWeight` via leurs wrappers `InvalidLink`
  existants, au lieu de le laisser tomber silencieusement ou d'inventer
  `E::default()` ; les arêtes sont triées avant tout contrôle, donc la
  première erreur est déterministe. `filter` et `transitive_reduction`
  gardent leurs signatures infaillibles : leur comportement de défaut sur
  entrée incohérente est désormais documenté dans leur rustdoc et tracé en
  P1 (variantes faillibles).
- *(tests)* **Migration des fixtures + suite de régression P0** — les tests
  de cycles/diamants/règles de domaine/chaîne profonde qui construisaient
  des liens sans poids via le bypass `get_mut` ont été déplacés dans
  `src/validation.rs`, où le helper crate-private `apply_link_raw`
  construit des graphes incohérents *pondérés* (l'API publique ne le permet
  pas : `link_weighted` valide, le bypass crée des liens sans poids, le
  JSON ne peut pas porter de poids). Le test d'import JSON profond vérifie
  désormais le refus fail-closed `MissingWeight`. Nouvelle suite
  `tests/p0_weight_integrity.rs` (21 tests) : les six probes de la revue
  avec assertions de variantes d'erreur exactes, atomicité sur erreur,
  poids `Clone` non-`Copy`, témoins déterministes et caractérisation du
  balayage borné.
- *(random)* **P0 — collisions de graines du PRNG supprimées** (MR 3
  `agent/fix-p0-date-rng`) : le générateur xorshift64* interne remappait
  les graines avec `seed | 1`, donc chaque paire pair/impair collisionnait
  — les graines 42 et 43 produisaient des séquences identiques et des DAG
  aléatoires identiques. `Rng::new` mappe désormais des graines non nulles
  distinctes vers des états distincts ; `0` reste aliasé à `1` par design
  (point fixe de xorshift en 0 — un mapping sans aucun alias de tout
  `u64` vers les états non nuls est impossible sans API faillible, dette
  P1). **Changement de comportement** : les séquences des graines
  **paires** changent par rapport au mapping historique — les inputs de
  benchmark générés avec la graine 42 (`benches/bench.rs`) et toute
  attente dépendant des séquences doivent être régénérés. Le même
  remapping a été corrigé dans la copie locale du PRNG de la démo `cidr`
  (`examples/demos/cidr.rs`). Probes de régression :
  `tests/p0_date_rng.rs` (paires pair/impair distinctes, déterminisme
  même graine, contrat d'alias du zéro, validité aux graines bornes)
  plus des tests unitaires sur les états du générateur dans
  `src/random.rs`.
- *(shortest-path)* **Deux résultats faux corrigés dans
  `src/shortest_path.rs` (revue 2026-12-29, lot 20, constats P2)**, chacun
  reproduit par un test en échec avant le correctif et épinglé vert après
  (`tests/shortest_path.rs`, nouveau fichier) :
  - **P2-1 — `astar` pouvait retourner un chemin sous-optimal avec une
    heuristique admissible négative loin du but.** La clé du tas était
    `Reverse(cost.to_bits())`, qui inverse l'ordre sur les `f64` négatifs :
    les entrées avec `f = g + h < 0` étaient dépilées après des `f` positifs
    plus grands (repro : `dist[but] = 10.0` au lieu de `2.0`). `key()` mappe
    désormais `f64` vers `u64` de façon monotone sur toute la plage (même
    mapping que `f64::total_cmp`) : l'optimalité vaut pour toute heuristique
    admissible, négative incluse. Pas de changement d'API ; rustdoc mise à
    jour.
  - **P2-2 — la famille `dag_longest_path*` relaxait les coûts non finis.**
    Contrairement à `dijkstra`/`astar` (qui les sautent), les trois variantes
    DAG acceptaient tout coût : un poids manquant rendu `+inf` par la fermeture
    documentée produisait un « plus long chemin » infini (`Some((chemin,
    inf))`), et `NaN` gagnait le maximum. Les trois variantes sautent désormais
    les coûts non finis (NaN inclus) — fail-closed, cohérent avec
    `dijkstra`/`astar` et avec `dag_longest_path_weighted` sur un lien sans
    poids. La sonde D1c (`tests/p0_determinism.rs`) est mise à jour pour épingler
    le nouveau résultat déterministe (`Some(0.0)` au lieu de `Some(NaN)`).
  Impact perf mesuré avec le nouveau groupe criterion `algos`
  (`benches/bench.rs`, n=1000 seed 42, rounds pré/post alternés épinglés sur un
  cœur) : pas de régression au-delà du bruit — dijkstra/astar ≈ 0 %,
  `dag_longest_path` entre -5,6 % et +4,5 % selon le round, dans le critère
  < 5 %.
- *(constraints)* **Garde self-loop dans `Constraints::check_link` (C5,
  note vault 125 — arbitrage design mainteneur 2026-12-29)** — un appel
  direct au trait `check_link(g, a, a)` retournait `Ok(())`
  (`reaches(a, a)` est faux), en contradiction avec le contrat documenté
  « no self-loops », alors que les gardes API (`validate_new_link` /
  `link_weighted`) rejetaient déjà `origin == dest` avec
  `LinkError::SelfLoop` avant d'appeler `check_link` (même sous
  `unchecked`). `Multitree::check_link` et `Dag::check_link` rejettent
  désormais `origin == dest` avec `LinkError::SelfLoop` en premier check
  O(1) (defense-in-depth) ; `DateRooted` hérite de la garde par délégation,
  sa règle date s'exécutant toujours en premier (`CannotUnrootDateNode`
  gagne sur un self-loop vers un nœud date). **Comportement de l'API
  publique inchangé** — seuls les appels directs au trait changent (`Ok` →
  `Err(SelfLoop)`). Rustdoc alignée (trait, deux impls, struct `Multitree`,
  ordre des checks `DateRooted`) ; 5 tests d'intégration dans
  `tests/c5_check_link_selfloop.rs` (anti-dérive : la suppression de la
  garde fait échouer les tests 1-3). Produit par un pipeline batch
  3 agents (baseline Criterion → modification → mesure après +
  vérification readonly, verdict CONFORME) ; médianes A/B entrelacées
  même session à ±2 % près sur les 5 benches `validate_new_link` — la
  garde O(1) est perf-neutre (les deltas inter-sessions de +5-12 % étaient
  de la dérive machine).
- *(validation)* **Le témoin `DanglingLink` d'un parent pendant est désormais
  dans le sens du lien** (`from = p`, `to = id`, lien parent→nœud), cohérent
  avec `DuplicateLink`/`AsymmetricLink` — il était inversé (`from = id`,
  `to = p`) dans les boucles parents de `validate_structure` et
  `first_dropped_by_compact_ids`. Les références enfants étaient déjà correctes.
  Épinglé par `dangling_parent_witness_is_in_link_direction` (MINEUR lot 20).
- *(model)* **`lowest_common_ancestor` (singulier) violait son contrat
  « plus petit id » en forêt multi-racines (MAJEUR)** — le BFS par niveaux
  supposait que tous les plus petits ancêtres communs sont à la même
  profondeur BFS, faux en forêt : dans `1→2→4, 3→4, 1→5, 3→5` (multitree
  valide), les LCA de (5, 4) sont {1, 3} aux profondeurs 2 et 1, et le BFS
  renvoyait `Some(3)` au lieu du `Some(1)` documenté. Après les fast paths,
  l'API singulière délègue désormais à `lowest_common_ancestors(a, b).first()`
  (l'API plurielle calcule l'ensemble complet trié par id). Test de
  régression avec le contre-exemple asymétrique (`check_invariants()` vide,
  `!has_diamond()`) dans `tests/lca_multi_root.rs`. Note : le cas
  incomparable paie désormais le coût de l'API plurielle (ancêtres communs +
  filtre de minimalité) pour la correction.
- *(entropy)* **`in_degree_entropy` calculait l'entropie des degrés SORTANTS
  (MAJEUR)** — la boucle accumulait une map `parent → nombre de nœuds le
  référençant comme parent`, c'est-à-dire le degré sortant du parent, pas le
  degré entrant du nœud. Sur le graphe asymétrique valide `1→2, 1→3, 2→4`
  elle renvoyait 1.5 bit (histogramme sortant {0:2, 1:1, 2:1}) au lieu de
  la vraie entropie entrante 0.811278 bit (degrés entrants [0,1,1,1],
  histogramme {0:1, 1:3}) ; la variante normalisée donnait 0.75 au lieu de
  0.405639. L'histogramme est désormais construit directement depuis le
  nombre de parents **existants** de chaque nœud (parents pendants toujours
  ignorés, fail-closed ; la soustraction `nodes().len() - indeg.len()`
  disparaît). Le probe qui verrouillait la valeur boguée
  (`probe_in_degree_entropy_coherent_graph_preserved`, attendant 1.5) est
  remplacé par un oracle indépendant
  (`probe_in_degree_entropy_asymmetric_oracle`) qui épingle
  0.8112781244591328 depuis une liste de degrés entrants écrite à la main.
  Les tests unitaire étoile/chaîne sont symétriques et ne distinguaient pas
  degrés entrants/sortants — ils passent toujours.
- *(io)* **`auto_from_node_link_json` / `auto_from_graphml` : la branche
  cyclique court-circuitait la validation (MAJEUR)** — les deux importateurs
  auto retournaient le témoin `AutoImport::Cyclic` sans appeler le lecteur
  fail-closed, si bien que les garanties structurelles du lecteur échappaient
  sur entrée cyclique : ids de nœuds dupliqués (node-link JSON ; la
  classification déduplique), extrémités non déclarées (les deux formats ;
  GraphML ajoutait des ids frais pour la classification), boucles sur soi,
  liens/arêtes dupliqués et payloads invalides. La validation structurelle
  s'effectue désormais **avant la classification** sur tous les chemins :
  plage des ids, ids dupliqués, extrémités non déclarées, boucles sur soi et
  liens/arêtes dupliqués sont rejetés avec les variantes d'erreur du lecteur ;
  les payloads sont validés par le lecteur sur les branches graphe et
  explicitement sur la branche cyclique avant le témoin (`make_payload` est
  toujours appelé exactement une fois par nœud sur chaque chemin).
  Changement de comportement : une entrée cyclique violant le contrat
  structurel du lecteur renvoie désormais l'erreur structurée au lieu d'un
  témoin. Tests : 6 cas cycliques invalides node-link JSON + 6 GraphML
  (tous en échec sur le code pré-fix) plus des contrôles cycliques valides
  épinglant le témoin et l'appel unique de `make_payload` par nœud. Les
  importateurs `routed_*` sont inchangés (la tolérance de la branche
  petgraph aux extrémités non déclarées est documentée).
- *(io)* **`routed_from_node_link_json` / `routed_from_graphml` : la branche
  petgraph court-circuitait la validation (MAJEUR, suite de la MR #140 qui
  laissait explicitement `routed_*` inchangés)** — les importateurs routés
  construisaient l'entrée cyclique directement depuis le document parsé sans
  les garanties indépendantes des contraintes du lecteur : boucles sur soi,
  liens/arêtes dupliqués et payloads invalides étaient **acceptés
  silencieusement** sur la branche petgraph (arêtes bouclantes, arêtes
  parallèles, ids de payload incohérents stockés sans erreur) alors que
  `auto_from_*` rejette les mêmes entrées. Les boucles sur soi et les
  liens/arêtes dupliqués sont désormais rejetés **avant la classification**
  sur tous les chemins (`InvalidLink(SelfLoop)` / `InvalidLink(AlreadyExists)`),
  et le contrat payload est vérifié explicitement sur la branche petgraph
  (`InvalidPayload` ; `make_payload` est toujours appelé exactement une fois
  par nœud, y compris les nœuds ajoutés à la volée). L'« escape hatch » de
  routage documenté est **conservé** : les extrémités non déclarées restent
  tolérées sur la branche petgraph uniquement (ajoutées à la volée avec un
  label vide) — sur les branches graphe le lecteur les rejette toujours, ce
  défaut unique reste donc dépendant de la branche par conception.
  Changement de comportement : une entrée cyclique portant boucles sur soi,
  liens/arêtes dupliqués ou payloads invalides renvoie désormais l'erreur
  structurée au lieu d'un graphe petgraph. Tests : 8 cas de rejet (5
  node-link JSON + 3 GraphML, tous en échec sur le code pré-fix) plus des
  contrôles épinglant l'escape hatch conservé (1 nouveau contrôle GraphML ;
  le contrôle JSON préexistait).
- *(centrality)* **Les centralités sur graphes incohérents comptaient les
  ids pendants malgré le contrat documenté « ignorés » (MAJEUR, préexistant
  à P6)** — le helper partagé `bfs_distances` conserve délibérément les ids
  pendants dans sa map de distances (contrat propre épinglé, utilisé par
  `descendant_ids`/`ancestor_ids`), mais `ancestor_distances` le réutilisait
  sans filtrer et `accumulate_from` (Brandes) laissait les enfants pendants
  entrer dans `dist`/`sigma`/`preds`. Mesures pré-fix : sur 1→2 avec un
  parent fictif 99 sur 2, `harmonic_centrality(2) = 2.0` et
  `closeness_centrality(2) = 2.0` au lieu de 1.0 (au-delà de la borne
  Wasserman–Faust) ; sur 1→2→3 avec un enfant pendant 99 sur 2,
  `betweenness_centrality(2) = 2.0` au lieu de 1.0 (crédit de cible
  fantôme). Fix : `ancestor_distances` filtre la map sur les nœuds
  existants, et `accumulate_from` ignore les enfants pendants dès la
  découverte — `bfs_distances` lui-même est inchangé (son contrat
d'inclusion reste épinglé). `degree_centrality*` filtrait déjà et n'est pas
  touché. Changement de comportement sur entrée incohérente uniquement :
  graphes cohérents bit-identiques. Tests : `tests/centrality_dangling.rs`
  (6 tests écrits en phase-0 contre le code non corrigé — 5 échouaient avec
  exactement les valeurs ci-dessus), dont l'oracle invariant « ajouter des
  ids pendants ne doit changer aucune centralité » sur DAGs aléatoires
  seedés.

- *(model)* **Refactor non-breaking — `model.rs` découpé en `src/model/`**
  (chantier A4, PR #155–#168) : types, graph, closure, queries, algos,
  hashing, serde et tests de régression déplacés en fichiers modules ;
  l'API publique est inchangée (réexports préservés), MSRV 1.89 intact.

### Documentation
- *(docs)* **Clarification du contrat des empreintes WL** (PR #172, noms
  mis à jour par cette PR) : `wl_fingerprint` et `wl_fingerprint_fast` ne
  sont pas des formes canoniques ni des preuves d'isomorphisme ; des
  empreintes égales ne prouvent pas l'isomorphisme, y compris pour la
  collision documentée C8 alterné / 2×C4 alterné. Ce ne sont pas des
  identifiants cryptographiques ni persistants garantis entre toolchains ou
  versions. Description du chemin rapide corrigée (exactement 2 rounds de WL
  bidirectionnel), rustdoc et README EN/FR alignés, et suppression de
  l'implication que ces empreintes peuvent servir d'identifiants de contenu
  Merkle/CAS dans `docs/domaines.md` et `docs/domaines.fr.md`. Aucun changement
  d'algorithme ; les renommages publics sont couverts par l'entrée Breaking
  ci-dessus.
- *(docs)* **Corrections de la passe de vérification des affirmations**
  (audit 2026-12-30 des affirmations documentées vs code, `origin/master`
  `6234e5e`) : migration de `docs/architecture.md` / `docs/en/architecture.md`
  / quickstarts vers le `NodeData` post-chantier A2 (identité + labelling
  seulement, adjacence dans `Graph::adj` lue via `Graph::children`/
  `Graph::parents`) ; annotation des entrées [Unreleased] remplacées par le
  chantier A2 (`UnexpectedAdjacency` vacuous de `try_add_node`, getters
  `Node::parents()`/`children()` supprimés, adjacence de `PayloadNode`) ;
  classifieur brut + conversions possédées marqués livrés dans
  `docs/roadmap{,.fr}.md` ; doc de feature `io` de `src/lib.rs` corrigée
  (aussi `graphml`), rustdoc `bottom_up_labels` périmée et lien intra-doc
  cassé vers `NodeData::add_child` supprimé par A2 (`src/entropy.rs`), intervalle
  `[start, end)` de `day_bounds` documenté, terminologie entropy
  « damping factor 0.15 » corrigée (probabilité lazy/teleport), affirmations
  de complexité `dag_longest_path`/`count_paths` alignées (O((V+E) log V),
  tri de Kahn à tas inclus), chiffres de performance du README rafraîchis
  (plage de notes de migration, 665 ms → 39–57 ms en v0.7.0, ~4,5 µs/lien
  courant), `docs/algorithmes.md` complété (entrées
  `topological_generations`/`lexicographical_topological_sort`/`to_dot`/
  `try_*` manquantes), `examples/onemax_lineage.rs` et
  `examples/bench_topological_order.rs` documentés dans `docs/exemples.md`,
  `domaines.md` ajouté à l'index `docs/README.md`, formulation CIDR
  « 20 000 requêtes » corrigée (check runtime vs test automatisé de
  12 000 requêtes). Point ouvert laissé à l'arbitrage du mainteneur :
  la référence de chapitre Cormen pour `dag_longest_path` (ch. 24.2 dans
  `docs/references.md` vs ch. 24.5 dans `src/shortest_path.rs`).
- *(model)* **Correction des affirmations « chemin unique ⇒ LCA unique »**
  (note plan 2026-12-29) : l'unicité de chemin ne vaut qu'entre nœuds
  *comparables*, et le LCA n'est unique que si les ancêtres communs sont
  comparables (racine unique par composante) ; avec plusieurs racines,
  plusieurs LCA incomparables sont possibles. Rustdoc corrigée pour
  `is_ancestor`, `lowest_common_ancestor`, `lowest_common_ancestors` et
  `Multitree`, plus `docs/architecture.md`, `docs/en/architecture.md`,
  `docs/algorithmes.md`, README EN/FR. La doc de `meld` a été auditée : aucun
  changement nécessaire (la validation maintient le résultat en multitree
  strict quel que soit le nombre de racines).
- *(contraintes)* Documentation explicite que les arbres et les forêts sont
  des cas particuliers de `Multitree` (rustdoc de `Multitree`,
  `ConstraintClass::Multitree` et `classify_raw_structure` ; README EN/FR ;
  `docs/architecture.md` + `docs/en/architecture.md`). Aucun changement de
  comportement.
- *(tests)* `classify_forest_as_multitree` (tests/model.rs) et
  `auto_json_forest_dispatches_to_multitree` (tests/io.rs) : une forêt
  déconnectée classifie `Multitree` via `Graph::classify_constraints` et
  `classify_raw_structure`, et route vers la branche `Multitree` de
  `auto_from_node_link_json`.
- *(random, validation)* les 4 générateurs publics (`try_random_multitree`,
  `random_multitree`, `try_random_dag`, `random_dag`) documentent désormais
  l'effet de la feature `unchecked` (le résultat multitree peut alors contenir
  des diamants ; le DAG reste acyclique par construction). La doc de l'enum
  `ValidationError` est allégée et documente `#[non_exhaustive]` et les témoins
  dans le sens du lien (MINEURs lot 20).

## [0.17.0] — 2026-12-25

### Modifié
- *(ci)* **Issue #4 — RUSTSEC-2026-0192 résolu** : le rendu des glyphes des
  snapshots TUI (`examples/tui.rs`) a migré d'`ab_glyph` vers **skrifa**
  (Google Fonts « fontations », alternative recommandée par RustSec ; son
  parser read-fonts n'a pas de ttf-parser dans sa chaîne). `ttf-parser`
  n'est plus dans l'arbre de dépendances et `cargo audit` est propre.
  Les contours de glyphes sont rasterisés par un petit pen scanline
  non-zero-winding maison avec supersampling vertical 4x (~200 lignes dans
  l'example) ; sortie snapshot vérifiée visuellement équivalente au rendu
  ab_glyph (mêmes positions de glyphes, ~1 % de pixels différents sur les
  seuls bords anti-aliasés).
- *(date)* **BREAKING** — la dépendance `time` est désormais **opt-in**
  derrière la nouvelle feature `dates` (`dates = ["dep:time"]`), alignant
  le modèle de dépendances sur celui de petgraph (cœur minimal runtime
  pur, tout le reste derrière des features). Sans `dates`, l'arbre de
  dépendances par défaut passe de 21 à 17 crates : `time` (et sa chaîne
  `libc`/`num_threads`/`deranged`/`powerfmt`/`time-macros`) a totalement
  disparu.
  - Derrière `dates` : tout le module `date` (`parse_date`,
    `format_date`, `DateRange`, `parse_date_flexible`, `day_bounds`,
    `today`, `now_timestamp`, `ts_to_local`, `format_ts_local`,
    `local_offset`, `ymd`…), `Node::is_completed_on_date` et
    `model::today()`. Les utilisateurs de ces items doivent ajouter
    `features = ["dates"]`.
  - **Inchangé dans toutes les configurations** : `is_date_name`,
    `validate_node_name` (règle « les noms format date sont réservés »),
    `Node::is_date_node` et le combinator `DateRooted` ne dépendent plus
    de `time` — `is_date_name` est ré-implémenté en validation calendaire
    stricte `YYYY-MM-DD` maison (années bissextiles grégoriennes
    proleptiques), avec un test de parité contre le parser de `time`
    (toutes les années 0000-9999 pour février, toutes les formes
    mois/jour pour des années représentatives, cas limites de format)
    qui tourne quand `dates` est activé. Un même graphe est validé
    identique que `dates` soit activé ou non.
  - Débloque aussi un futur cœur `no_std` (`time` était le blocant
    connu).

### Added
- *(io)* `routed_from_node_link_json` / `routed_from_graphml` +
  `RoutedImport` — **complète l'issue #7** : imports pleinement routés.
  Comme les readers `auto_from_*`, mais les données cycliques sont routées
  vers un **`petgraph::Graph`** (feature `petgraph-compat` requise) au lieu
  d'un simple témoin : indices petgraph séquentiels dans l'ordre de
  déclaration, l'id mirt vit dans le payload, les extrémités non déclarées
  sont ajoutées à la volée (comportement de routage documenté), les ids
  dupliqués restent rejetés en amont. L'API `auto_from_*` est inchangée.
- *(model)* `Graph::classify_constraints()` + `ConstraintClass` —
  classification structurelle des contraintes (issue #7, volet « detect ») :
  dit si la structure d'un graphe satisfait les invariants stricts
  `Multitree`, seulement `Dag` (acyclique avec diamants), ou contient un
  cycle orienté (hors périmètre mirt) — chacun avec un **témoin** (paire
  diamant à deux chemins distincts, ou cycle en ordre de liens).
  Déterministe ; lit l'adjacence payload donc fonctionne sur données
  incohérentes/non validées. Détection de cycle par Kahn + extraction de
  témoin par marche de parents ; détection de diamant par la règle des
  ancêtres disjoints (même règle que `link_weighted`), cross-validée contre
  la validation existante sur 270 DAGs aléatoires seedés.
- *(io)* `auto_from_node_link_json` / `auto_from_graphml` + `AutoImport` —
  readers à dispatch automatique (issue #7, « detect + dispatch ») :
  classifient la structure importée puis construisent sous les
  **contraintes les plus larges qui l'acceptent** (`Multitree` ou `Dag`) ;
  une entrée cyclique retourne le cycle témoin sans construire de graphe
  (le routage vers petgraph reste le suivi).
- *(model)* `intersection(other)` + `difference(other)` — complète la
  famille d'opérations ensemblistes (A7) aux côtés de `union` : nœuds/liens
  communs (payloads et poids clonés depuis `self`) et self-moins(other)
  (liens pendants droppés), toutes deux fail-closed via `link_weighted`
  sur inputs incohérents, déterministes (ordre d'ids croissant), sémantique
  networkx. L'ensemble des nœuds de `self` est partitionné en deux (leur
  `union` le reconstruit) ; property-testé sur DAGs aléatoires seedés,
  incluant la sémantique exacte des liens conservés/droppés et la
  reconstruction exacte en cas reflexif.
- *(model)* `max_antichain()` + `min_chain_cover()` — la paire de Dilworth
  reportée de #41 : plus grande antichaîne du poset d'accessibilité et
  partition en chaînes minimum, toutes deux calculées depuis un couplage
  biparti maximum sur le graphe de comparabilité (fermeture transitive
  stricte, chemins augmentants de Kuhn déterministes) avec reconstruction
  par atteignabilité alternée de König. Les deux comptes valent `n − m`
  (dualité de Dilworth). Déterministe (ordre d'ids croissant).
  Property-testé contre l'énumération par force brute sur 960 DAGs
  aléatoires seedés (n ≤ 8) plus vérifications de dualité et de validité
  de partition sur multitrees aléatoires. Aucune nouvelle dépendance.
- *(io)* Nouveau module `io` (feature `node-link-json`) :
  `from_node_link_json(json, make_payload)` — reader node-link JSON
  fail-closed, symétrique de `to_node_link_json` et compatible avec les
  exports networkx `node_link_data` (champs supplémentaires ignorés). Ids
  dupliqués rejetés (`NodeLinkError::DuplicateNode`) ; chaque lien passe par
  `link_weighted` donc cycles, diamants (contraintes strictes) et
  extrémités inconnues sont rejetés (`NodeLinkError::InvalidLink`) — aucun
  graphe partiel. Construction du payload déléguée à une closure (les
  labels sont des chaînes opaques — l'export écrit des représentations
  Debug). Ids entiers non négatifs requis ; les poids ne sont pas portés
  par le format (`E::default()`). Feature optionnelle pour garder le build
  par défaut sans dépendance (serde_json était déjà une dev-dependency —
  aucun nouveau crate dans l'arbre) ; sous `unchecked`, la validation est
  sautée comme `link_weighted`. Volet de #42 (phase 5, milestone v0.21.0) ;
  reader GraphML en attente d'une décision sur la dépendance parser XML.
  Ré-arbitre aussi l'issue #15 pour le chemin reader : les readers
  valident à l'import.
- *(io)* `from_graphml(xml, make_payload)` (feature `graphml`) — reader
  GraphML fail-closed, symétrique de `to_graphml` et tolérant aux
  dialectes réels (yEd/Gephi/networkx : ids string, préfixes de
  namespace, éléments/attributs inconnus ignorés, edges avant les nodes,
  forme étendue `<edge></edge>`). Les ids string GraphML sont mappés vers
  des ids internes séquentiels dans l'ordre de déclaration ;
  `make_payload(internal_id, original_id, label)` reçoit les deux. Seuls
  les graphes dirigés sont acceptés (`edgedefault="undirected"` est
  rejeté, fail-closed) ; ids dupliqués, attributs manquants, extrémités
  non déclarées et liens violant les contraintes sont rejetés avec des
  erreurs structurées (`GraphMlError`) — aucun graphe partiel. Les
  entités XML (prédéfinies + numériques) sont résolues dans les labels ;
  les entités inconnues sont rejetées. Le parser XML (`quick-xml` 0.43,
  MIT, MSRV 1.86, sans features par défaut) est une dépendance
  **optionnelle**, activée uniquement par la feature `graphml` — selon la
  politique de dépendances du mainteneur (comme `dates`), l'arbre par
  défaut reste à 17 crates. Clôt le volet GraphML de #42.
- *(model)* Ajout de `count_paths(from, to)` (comptage de chemins par DP
  sur ordre topologique, O(V+E), saturant à u64::MAX ;
  `count_paths(a,a)=1`, extrémités inconnues → 0),
  `all_topological_sorts(limit)` (énumération par backtracking Kahn avec
  **garde `limit` obligatoire** — `TopologicalSortsError::LimitExceeded`
  dès qu'un (limit+1)-ème ordre existerait ; ordre déterministe par id
  croissant), `is_antichain(nodes)` (incomparabilité deux à deux, O(k²) ;
  ids inconnus → false), `contract_nodes(keep, merge)` (contraction
  atomique clone-on-write, chaque lien redirigé validé contre les
  `Constraints` du graphe — création de cycle/diamant échoue avec
  `ContractError::InvalidLink` et laisse le graphe inchangé ; arêtes
  keep↔merge droppées en self-loops, doublons ignorés, poids préservés),
  et `union(other)` (union disjointe, `UnionError::NodeIdConflict` sur ids
  partagés, re-validation des liens fail-closed) — clos #41 (phase 4 du
  plan inspiré de jgrapht-rs, milestone v0.20.0). Plus grande antichaîne
  (Dilworth/matching sur fermeture transitive) reportée, voir issue #41.
  Tests : valeurs connues + property tests vs énumération `paths_between`
  (count_paths) et validation de respect des arêtes (tris topologiques)
  sur DAG aléatoires seedés ; tests d'atomicité des contractions échouées.
- *(community)* Ajout de `label_propagation_communities(seed)` (Raghavan et
  al. 2007) et `louvain_communities(seed)` (Blondel et al. 2008) — clos #40
  (phase 3 du plan inspiré de jgrapht-rs, milestone v0.19.0). Les deux
  détectent des communautés sur la projection non orientée partagée et
  retournent des partitions compatibles avec `modularity`, réétiquetées
  déterministement 0..K et **déterministes pour une graine donnée**.
  Propagation d'étiquettes : mises à jour asynchrones en ordre mélangé
  seedé, étiquette la plus fréquente parmi les voisins (départage → plus
  petite étiquette), arrêt à stabilité ou 100 tours. Louvain : déplacements
  locaux avec gain de modularité incrémental exact (ne diminue jamais Q) +
  agrégation en super-nœuds pondérés avec boucles, jusqu'à absence de
  réduction. Vérifiés sur le graphe « deux triangles » (optimum connu
  Q = 5/14 retrouvé pour les graines 1..=5 par les deux), tests de
  déterminisme, et property test Q(Louvain) ≥ Q(singletons) sur DAG
  aléatoires seedés. `Rng` (xorshift64*) passé `pub(crate)` avec helper
  `shuffle` pour les ordonnancements seedés.
- *(structure)* Nouveau module `structure` — clos #39 (phase 2 du plan
  inspiré de jgrapht-rs, milestone v0.18.0) : `core_number` (décomposition
  en k-cores sur la projection non orientée, élimination par degré minimum
  avec tas paresseux + correction « max avec voisins retirés »,
  Batagelj–Zaversnik), `degeneracy`, `clustering_coefficient` (local,
  Watts–Strogatz) et `transitivity` (globale). Tous sur la projection non
  orientée, sémantique networkx, best-effort sur graphes incohérents.
  Property-testés contre pruning itératif naïf (cores) et énumération de
  triplets (triangles) sur DAG aléatoires seedés.
- *(refactor)* Extraction de la projection non orientée dans un helper
  interne partagé `src/projection.rs` (`UndirectedProjection`), désormais
  utilisé par `community::modularity` (comportement inchangé, tests verts)
  et par le nouveau module `structure` — sémantique unique pour toutes les
  mesures sur projection non orientée.
- *(centrality)* Ajout de `closeness_centrality`, `harmonic_centrality`,
  `degree_centrality` + `in_degree_centrality`/`out_degree_centrality`
  (module `centrality`) — clos #38 (phase 1 du plan inspiré de jgrapht-rs,
  milestone v0.17.0). Sémantique entrante pour les graphes orientés
  (défaut networkx) : closeness avec la formule de Wasserman–Faust
  « improved » `((r-1)/s) * ((r-1)/(n-1))` (pénalise les nœuds que seule
  une fraction du graphe atteint), harmonique = somme des `1/d(u→v)` sur
  les ancêtres atteignables (robuste aux graphes déconnectés), degrés
  normalisés par `n-1`. O(V·(V+E)) via un BFS sur les parents par nœud ;
  best-effort sur graphes incohérents. Property-testées contre une
  référence naïve all-pairs (BFS) et contre la map de poids (degrés) sur
  DAG aléatoires seedés. Eigenvector volontairement écartée : la matrice
  d'adjacence d'un DAG est nilpotente, l'itération de puissance est
  dégénérée.
- *(petgraph-compat)* Implémentation de `NodeCount` (sur `Graph`), `IntoEdges`
  et `IntoEdgesDirected` (sur `&Graph`, best-effort : nœud inconnu → itérateur
  vide, pas de panic) — clos #44. Nouvellement vérifiés par compilation
  **et exécution** sur ids 1-based à trous (petgraph 0.8.3,
  `tests/petgraph_compat.rs`) : `all_simple_paths`, `dijkstra`,
  `bidirectional_dijkstra`, `astar`, `bellman_ford` (+ `find_negative_cycle`),
  `spfa`, `johnson` (all-pairs), `min_spanning_tree` (+ `_prim`),
  `dsatur_coloring`, `maximum_matching`. `page_rank`, `k_shortest_path`,
  `articulation_points` se débloquent aussi mais requièrent des **ids
  compacts** (0..n, cf. `compact_ids()`) — ils allouent par `node_count()`
  et indexent par `to_index()`, même piège que le `StableGraph` de petgraph.
  `NodeCompactIndexable` est délibérément **non** implémenté (ids stables
  avec trous ; petgraph exclut aussi son propre `StableGraph`), donc
  `connected_components`/`floyd_warshall` restent indisponibles — utiliser
  `johnson` pour l'all-pairs. Flot max (`ford_fulkerson`/`dinics`) :
  nécessite `EdgeCount`/`EdgeIndexable`/`DataMap` (hors scope).
- *(tests)* Ajout de `tests/petgraph_compat.rs` — contrepartie exécutable
  permanente de `docs/petgraph-compat.fr.md` : la surface d'algorithmes
  vérifiée sur graphes à trous et compacts, pour que la surface documentée
  ne dérive pas.

### Documentation
- *(docs)* Ajout de `docs/petgraph-compat.fr.md` (+ EN) — surface **vérifiée**
  de la feature `petgraph-compat` : algorithmes vérifiés par compilation
  **et exécution** sur `&Graph` contre petgraph 0.8.3 (2026-12-22) : tri
  topologique, SCC (tarjan/kosaraju), accessibilité, `is_cyclic_*`,
  `is_bipartite_undirected`, `dominators::simple_fast`, `bridges`,
  `greedy_matching`, export DOT. Documente les algorithmes **non**
  disponibles sur `&Graph` aujourd'hui et pourquoi (impls manquantes
  `IntoEdges`/`NodeCount`/`NodeCompactIndexable`/`GetAdjacencyMatrix` ;
  algorithmes bornés par `GraphIndex` bloqués par design). Corrige la
  sur-affirmation précédente « tous les algorithmes petgraph tournent
  directement » dans le rustdoc du module, le commentaire de feature du
  `Cargo.toml` et les READMEs (docs uniquement, aucun changement de
  comportement).
- *(docs)* Roadmaps FR/EN : item documentation petgraph-compat marqué
  fait, référence des milestones du plan d'intégration v0.17.0–v0.21.0
  (issues #37–#42) sur les items de lacunes restantes, et ajout de
  **jgrapht-rs** (port Rust officiel de JGraphT, crate `jgrapht` 1.0.2)
  au comparatif bibliothèques — couvre la plupart des lacunes
  algorithmiques mais pas les différenciateurs cœur de mirt (multitree
  strict, `Graph<C: Constraints>`, `DateRooted`, modules date/entropie,
  transactions) ; licence EPL-2.0/LGPL-2.1 et adoption jeune en font un
  complément, pas une dépendance. Closes #37.

## [0.16.0] — 2026-12-21

### Ajouté
- *(community)* Ajout de `modularity(partition)` (module `community`) —
  modularité Q de Newman-Girvan d'une partition utilisateur sur la
  projection non orientée (sémantique networkx), avec `ModularityError`
  structurée (nœuds manquants/inconnus) et gestion du graphe sans arêtes.
  Property-testée contre la formule en double somme sur DAG aléatoires
  seedés. Brique de base de la détection de communautés Louvain prévue ;
  partie 1 du chantier communautés du comparatif du 2026-12-21.
- *(centrality)* Ajout de `betweenness_centrality()` +
  `betweenness_centrality_normalized()` (module `centrality`) — betweenness
  non pondéré orienté de Brandes, O(V·E) ; révèle goulots et hubs
  (sémantique networkx/igraph ; petgraph ne l'a pas). Property-testé contre
  une énumération naïve de tous les plus courts chemins sur DAG aléatoires
  seedés. Comble la lacune n°1 du comparatif bibliothèques du 2026-12-21
  (roadmaps FR/EN).
- *(examples)* Ajout de `examples/cidr_lpm.rs` + `examples/demos/cidr.rs`
  partagé — démo d'analyse de réseaux IP : table de routage CIDR modélisée
  en arbre d'inclusion de préfixes sur `Graph<Multitree>` (payload
  `NodeData` personnalisé), plus longue correspondance de préfixe par
  descente d'arbre O(profondeur) vs scan naïf O(n) (validés identiques sur
  20 000 requêtes aléatoires seedées ; ~2x mesuré à 1 000 préfixes, ~10x à
  10 000, release), préfixe commun couvrant le plus profond de deux hôtes
  via `lowest_common_ancestor` sur routes hôtes `/32`, export DOT. Helpers
  de données : `FromStr` pour les littéraux CIDR (`"10.1.2.0/24"`, IP nue =
  route hôte `/32`, bits hôte mis à zéro) et `Prefix::host`, anatomie de
  subnet (`broadcast`, `wildcard`, `first_host`/`last_host`, `hosts()`,
  `host_count()` — avec cas limites `/31` RFC 3021 et `/32`), découpage
  paresseux `subnets(new_len)` et `summarize()` — plus petit préfixe
  couvrant un ensemble de préfixes (summary route / agrégation).
  Documenté dans `docs/exemples.md`, `docs/domaines.fr.md` et les READMEs.
- *(binder)* Ajout de `binder/exemples.ipynb` — notebook d'exemples
  rejouables (kernel Rust/evcxr) avec graphes SVG inline : DAG de tâches,
  contraintes `Multitree` vs `Dag` (diamant/cycle), requêtes (LCA pluriel,
  ancêtres, plus long chemin surligné en rouge), entropie de degrés +
  `random_dag` seedé, exports DOT/JSON. Moteur SVG maison zéro dépendance
  (layout par générations topologiques, wrapper `Viz` + `evcxr_display()`).
  Documenté dans `docs/exemples.md` et les READMEs.

### Modifié
- *(docs)* Ajout d'une section « Comparatif bibliothèques — lacunes
  restantes » dans les roadmaps (FR/EN), audit 2026-12-21 : mirt master
  croisé avec petgraph 0.8 (vérifié dans le registry cargo), networkx,
  igraph et rustworkx — 11 mécanismes de l'audit désormais livrés, lacunes
  restantes priorisées (centralité de betweenness, communautés Louvain,
  doc de la surface petgraph-compat, k-core/clustering, readers, items
  structurels).
- *(binder)* Allègement de l'image Docker de démo (`binder/Dockerfile` +
  `binder/Dockerfile.base`) : pas de debuginfo en profil dev
  (`CARGO_PROFILE_DEV_DEBUG=0`), artefacts incrementaux et caches du
  registry cargo supprimés après les builds, registry rouvert pour
  l'utilisateur runtime — mesuré le 2026-12-21 sur disque : image de base
  ~2,45 Go → ~1,74 Go (-29 %), image démo complète ~5,06 Go → ~3,0 Go
  (-41 % ; compressé 1,13 Go → 690 Mo). Exécution du notebook revérifiée
  de bout en bout sur l'image allégée.

## [0.15.0] — 2026-12-21

### Ajouté
- *(validation)* Ajout de `validate_global()` + trait `GlobalConstraints` — validation globale structurée (phase 1 du plan, PR #21)
- *(builder)* Ajout de `GraphBuilder` — construction par lot déclarative, fail-closed (phase 2 du plan, PR #22)
- *(transaction)* Ajout de `GraphTransaction` MVP clone-on-write + migrations (phase 3 du plan, PR #23)
- *(model)* Ajout de `try_compact_ids()` — variante stricte refusant les entrées incohérentes

Validation globale, builder déclaratif et transactions atomiques — le plan
d'intégration préparé à partir de l'analyse Radiate (PR #20–#23) :

- **`validate_global()` + `GlobalConstraints`** (PR #21) : validation globale
  structurée avec témoins (`ValidationError`, `#[non_exhaustive]`), dans un
  trait séparé de `Constraints` pour ne pas casser les implémenteurs
  externes. `check_invariants()` inchangé. Témoins déterministes, aucun panic
  sur entrée incohérente, checks structurels O(V+E) espéré.
- **`GraphBuilder`** (PR #22) : accumulation d'un journal typé `BuildOp`
  (références avant déclaration autorisées), matérialisation à `build()` via
  des primitives brutes crate-private, graphe retourné uniquement après succès
  de `validate_global()` (fail-closed). `BuildError` porte l'index de
  l'opération fautive. `build()` garde la closure dormante (décision phase 0),
  `build_with_closure()` la reconstruit en opt-in. Mesuré : ~57x plus rapide
  que le lien-par-lien checked en ordre inverse (856 ms → 15 ms à n=1000
  dense), ~2,7x plus lent en ordre forward — coût assumé et documenté dans
  [docs/benchmarks.fr.md](docs/benchmarks.fr.md).
- **`Graph::transaction()`** (PR #23) : MVP clone-on-write — opérations sur
  un clone privé, `commit()` / `rollback()` / `commit_with(validateur)` ;
  l'original (nodes, weights, adjacency **et closure incrémentale**) est
  strictement inchangé en cas d'erreur. `duplicate_subtree` et `meld`
  migrés (un échec de greffe `DateRooted` en cours d'écriture laisse
  désormais le graphe inchangé — test de régression ajouté) ;
  `try_compact_ids()` variante stricte ajouté. Surcoût ~2 % par rapport à
  l'exécution directe sur 100 liens validés (clone seul 257 µs à n=1000) ;
  le journal in-place optimisé reste reporté en attendant les mesures.
- **Phase 0** (PR #20) : caractérisation de la closure — 11 tests verrouillant
  le comportement actuel, commentaires de doc corrigés (aucune reconstruction
  automatique/paresseuse de closure n'existe), baseline Criterion documentée ;
  décision : `Graph::default()` garde `closure_valid = false` (closure
  dormante, `rebuild_closure()` explicite en opt-in). Correctif aussi :
  témoins de cycle déterministes (`find_cycle` starts triés).

Aucun breaking change (cargo-semver-checks : tous les checks passent). MSRV
1.89 préservé, aucune nouvelle dépendance.

### Tests
- *(model)* Caractérisation phase 0 de la closure — tests, corrections de doc, baseline Criterion (PR #20)
- *(validation)* 19 tests pour `validate_global` — unitaires + intégration, dont graphe profond 100k sans débordement de pile, property test vs `check_invariants` (PR #21)
- *(builder)* 18 tests pour `GraphBuilder` — dont property test vs lien-par-lien sur séquences d'ops aléatoires (PR #22)
- *(transaction)* 21 tests pour les transactions — atomicité closure comprise, rollback, validateurs de commit, property test tx vs direct (PR #23)

### Documentation
- *(benchmarks)* Baseline politique de closure (phase 0), baseline GraphBuilder (phase 2), baseline transactions (phase 3) — [docs/benchmarks.fr.md](docs/benchmarks.fr.md) (+ mirror EN)
- *(readme)* Liste Features mise à jour — `validate_global`, `GraphBuilder`, transactions, `try_compact_ids`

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
  (toujours ~28x mieux que le ~1 ms d'avant 0.7.0). Le chiffre 164 ns avait été
  mesuré avec le check diamant incomplet corrigé ci-dessus (attrapé par un
  property test de 2000 opérations) ; le check corrigé coûte **35,8 µs/lien**.

## [0.7.0] — 2026-12-20

### Ajouté
- `remove_node(id)` — suppression d'un nœud et de ses liens incidents, **ids stables**
  (trous conservés), plus `compact_ids()` pour renuméroter en `0..n` à la demande.
- `dag_longest_path` / `dag_longest_path_length` / `dag_longest_path_weighted` —
  plus long chemin du DAG en **O(V+E)** par relaxation topologique, **coûts négatifs admis**.
- `rebuild_closure()` — fermeture transitive incrémentale (`desc`/`anc`) maintenue paresseusement.

### Modifié (breaking)
- `Constraints::check_link` reçoit désormais le graphe **sans** l'arête tentative
  `origin -> dest` et doit répondre « l'ajouter violerait-il la contrainte ? »
  (checks de reachabilité locaux, plus de clone par lien). Les impls de
  contraintes custom doivent s'adapter.

### Performance
- `validate_new_link` : ~1 ms → **164 ns** (−99,9 %)
- Build + ops DAG n=1000 : 665 ms → **39–57 ms**

## [0.6.0] — 2026-12-16

### Modifié (breaking)
- `Graph` gagne un 4ᵉ paramètre de type `Ix: IndexType` (défaut `i64` ;
  le code existant `Graph` / `Graph<Dag>` est inchangé, et `NodeId` reste
  exporté (alias de `i64`).
- Nouveau module `index` : `IndexType` implémenté pour `u16, u32, u64, usize, i16, i32, i64`.
- `Node`, `NodeData`, `LinkError`, `SubtreeDiff`, `ShortestPaths` génériques sur `Ix` :
  un payload custom écrit `impl NodeData<Ix> for MonPayload`, et
  `Constraints::check_link` prend des extrémités `Ix` (ex.
  `Graph<Multitree, Node<u32>, (), u32>`).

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
  par défaut `Multitree`/`Dag` sont désormais **purement structurelles**, et un lien
  dont la destination est nommée `YYYY-MM-DD` est accepté par défaut.
  Opt-in via `Graph<DateRooted<Multitree>>` (`DateRooted<Dag>` fonctionne aussi).
- `Constraints::check_link` reçoit désormais les extrémités du lien tentative :
  `fn check_link<N: NodeData, E>(g: &Graph<Self, N, E>, origin: NodeId, dest: NodeId) -> Result<(), LinkError>`.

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
- `Constraints::check_link` générique en `N`/`E` :
  `fn check_link<N: NodeData, E>(g: &Graph<Self, N, E>) -> Result<(), LinkError>`.
  `Graph` devient `Graph<C = Multitree, N = Node, E = ()>` — le code existant
  `Graph` / `Graph<Dag>` est inchangé.

## [0.3.0] — 2026-12-15

### Modifié (breaking)
- `Graph::nodes` est désormais privé ; utiliser l'accesseur en lecture seule `nodes()`.

### Ajouté
- `#[non_exhaustive]` sur `LinkError`, `Status`, `SortMode` — le code en aval
  qui filtre exhaustivement sur ces enums doit ajouter un bras joker.
- `#[must_use]` sur les requêtes pures ; `filter(impl Fn)` ; `PartialEq/Eq` pour `Graph`.
- `[lints]` dans Cargo.toml (missing_docs, unsafe_code=forbid, clippy unwrap_used=deny).

## [0.2.0] — 2026-12-14

### Ajouté
- `Graph<C: Constraints = Multitree>` : multitree strict par défaut, `Graph<Dag>`
  pour les graphes acycliques généraux.
- `lowest_common_ancestors` (pluriel) pour tout DAG ; LCA singulier réservé au strict.
- Générateur `random_dag`.

Note de migration (depuis 0.1.0) : aucune — `Graph` sans paramètre de type reste
le multitree strict ; seul le code qui nommait explicitement le type dans une
signature doit écrire `Graph<Multitree>`.

## [0.1.0] — 2026-12-14

### Ajouté
- Extraction depuis grit-rs : multitree strict (pas de cycles, pas de diamants).
- `model.rs` + 16 fonctions + `random.rs` + `date.rs` + `sort.rs`.
- Première publication sur crates.io.

[0.19.0]: https://github.com/Ciriol/mirt/releases/tag/v0.19.0
[0.18.0]: https://github.com/Ciriol/mirt/releases/tag/v0.18.0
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
