# Roadmap mirt-core

Feuille de route du projet. Dernière mise à jour : 2026-12-31
(état v0.19.0 du 2026-12-31).

🇬🇧 [English version](roadmap.md)

## Livré ✅

| Version | Date | Contenu |
|---------|------|---------|
| v0.1.0 | 2026-12-14 | Extraction depuis grit-rs, multitree strict, première publication crates.io |
| v0.2.0 | 2026-12-14 | Contraintes généralisées `Graph<C: Constraints>`, `Graph<Dag>`, LCA pluriel |
| v0.3.0 | 2026-12-15 | Correctifs revue experte : `nodes` privé, `#[non_exhaustive]`, `[lints]` |
| v0.4.0 | 2026-12-15 | Payload générique `N: NodeData`, poids d'arêtes `E`, dijkstra/astar, dominateurs, petgraph-compat |
| v0.5.0 | 2026-12-15 | `DateRooted<C>` opt-in, contraintes par défaut purement structurelles |
| v0.5.1 | 2026-12-15 | Docs bilingues à jour sur crates.io |
| v0.5.2 | 2026-12-15 | Documentation utilisateur FR complète dans `docs/` |
| v0.6.0 | 2026-12-16 | Généricité `Ix: IndexType` (u16/u32/u64/…) |
| v0.7.0 | 2026-12-20 | `remove_node` + ids stables, `dag_longest_path` O((V+E) log V), fermeture transitive incrémentale |
| v0.7.1 | 2026-12-20 | Correctif détection diamant, hardening robustesse import |
| v0.8.0 | 2026-12-20 | Module `date` (DateRange, parse_date_flexible), module `entropy`, exemple `vault_import`, docs bilingues, AGENTS.md |
| v0.9.0 | 2026-12-20 | `topological_generations()` (couches), `to_dot()` (export Graphviz), keywords/topics enrichis |
| v0.10.0 | 2026-12-20 | `lexicographical_topological_sort()`, `edge_weight_mut()`, `to_graphml()`, `to_node_link_json()` |
| v0.11.0 | 2026-12-20 | Feature `unchecked` (build rapide sans validation), benchmarks cross-librairies documentés |
| v0.11.1 | 2026-12-20 | Correctif snapshots PNG du TUI (blanc-sur-blanc `Color::Reset`), assets régénérés |
| v0.12.0 | 2026-12-20 | Exemple `phylo.rs` (parser Newick, MRCA, détection hybridation), phylogénie dans domaines |
| v0.13.0 | 2026-12-20 | Exemple `vault_health.rs` (diagnostic vault : orphelins, liens cassés, hubs, backlinks, verdict de contrainte) + parser partagé, CI tests exemples + actions node24, supply-chain (image png-only, doc deny.toml) |
| v0.14.0 | 2026-12-21 | Démo interactive zero-install (notebook Binder + Codespaces + miroir GESIS, badges en tête de README), **audit de sécurité lots A+B** — 11 alertes code-scanning corrigées (ids de conflit meld, `node_bound` ids stables, `has_back_edge` composantes déconnectées, terminaison des traversées Kahn, `height` sûr face aux cycles, hashing/`compact_ids`/`backprop`/`sort_children` sans panic, filtrage des poids orphelins + reconstruction de chemin bornée), première contribution externe (PR #8), outillage release (git-cliff, release-plz dry-run), workflow PR en vigueur |
| v0.14.1 | 2026-12-21 | **Audit de sécurité lot C** — échappement XML dans `to_graphml` (alerte #4), `transitive_reduction` polynomiale (alerte #6, aussi ~28 % plus rapide), alerte #5 dismissed en faux positif, issue #15 fermée ; **follow-ups perf** (PR #16/#19) récupérant le surcoût des gardes — chaque benchmark revenu au niveau ou en dessous de la baseline v0.13.0, `dag_longest_path_weighted` 63 % plus rapide qu'avant les fixes ; `docs/benchmarks.fr.md` (+EN) |
| v0.15.0 | 2026-12-21 | **Validation globale, builder déclaratif, transactions atomiques** — plan d'intégration issu de l'analyse Radiate (PR #20–#23) : `validate_global()` + `GlobalConstraints` + `ValidationError` structuré avec témoins (PR #21), `GraphBuilder` construction par lot fail-closed avec erreurs indexées par opération, références avant déclaration (PR #22), `Graph::transaction()` MVP clone-on-write + migrations `duplicate_subtree`/`meld` + variante stricte `try_compact_ids()` (PR #23) ; caractérisation phase 0 de la closure, décision closure dormante, témoins de cycle déterministes (PR #20) ; baselines documentées dans `docs/benchmarks.fr.md` (+EN) |
| v0.16.0 | 2026-12-21 | **Démo analyse réseaux IP + fonctions d'analyse de graphes** — démo CIDR `examples/cidr_lpm.rs` + helpers de données (`FromStr`, anatomie de subnet, `subnets()`, `summarize()`) (PR #30–#32, #35), **centralité de betweenness** (Brandes O(V·E), module `centrality`, PR #34/#35), **score de modularité** (module `community`, PR #35), section comparatif bibliothèques « lacunes restantes » dans les roadmaps (PR #33) |
| v0.17.0 | 2026-12-25 | **Plan d'intégration jgrapht-rs phases 1–5 + routeur d'import** — module `centrality` (closeness/harmonique/degrés, #38), module `structure` (k-core, clustering, transitivity, #39), détection de communautés (label propagation + Louvain, #40), énumération & transformations (`count_paths`, `all_topological_sorts`, `is_antichain`, `contract_nodes`, `union`, #41), readers (node-link JSON PR #50, GraphML PR #53, #42), paire de Dilworth `max_antichain`/`min_chain_cover` (PR #54), `intersection`/`difference` (PR #55), classifieur de contraintes + readers auto-dispatchés + imports routés vers petgraph (PR #56/#57, **#7 close**), traits visiteur petgraph-compat (PR #43/#44) ; **`time` passe en opt-in** derrière la feature `dates` — BREAKING, arbre par défaut 21→17 crates (PR #52) ; rendu TUI ab_glyph→skrifa, RUSTSEC-2026-0192 résolu (PR #59, #4 close) ; deny.toml allow-list stricte + pin criterion documenté (PR #58, #3/#5 closes) |
| v0.18.0 | 2026-12-31 | **Forme canonique exacte + renommage des empreintes WL (BREAKING)** — `CanonicalForm` / `canonical_form*` / `canonical_hash*` (retournant `Result`) par individualisation-raffinement avec réductions invariantes (décomposition en composantes faiblement connexes, cellule cible minimale, élagage par transpositions prouvées), budget sur le travail (`DEFAULT_CANONICAL_WORK_LIMIT`) + plafond 2048 nœuds (`MAX_CANONICAL_NODES`) — PR #173 ; `canonical_hash*` renommés `wl_fingerprint*` (PR #173, supplante la doc-only #172) ; `Graph::update_payload` atomique + `PayloadUpdateError`, `get_mut` déprécié (PR #161) ; `Graph::deserialize_validated` (PR #171) ; découpage A4 de `model.rs` en `src/model/` (PR #168) ; série de 51 benchs criterion + baseline (PR #169/#170) ; durcissement imports/validation (PR #140/#144), fix centralités ids pendants (PR #145), oracles mathématiques indépendants (PR #142), passe docs de vérification des affirmations (PR #153), empreinte WL bidirectionnelle (PR #147) |
| v0.19.0 | 2026-12-31 | **Durcissement de l’API de mise à jour des payloads + fix des ids dupliqués serde + oracle canonique étendu** — `Graph::update_payload(id, deep_clone, update)` rend explicite la précondition de copie profonde indépendante et supprime la borne `N: Clone` (BREAKING pre-1.0, PR #176) ; la désérialisation wire serde refuse désormais immédiatement les ids de nœuds dupliqués pour `Deserialize` et `deserialize_validated` (PR #175) ; oracle de la forme canonique exacte étendu aux graphes exhaustifs à 4 nœuds, aux graphes seedés à 5/6 nœuds, aux renumérotations et aux fixtures multi-composantes (PR #177) |

Les dates ci-dessus sont les dates de publication en heure locale (CET,
UTC+1) — crates.io affiche des dates UTC, ce qui décale les versions publiées
autour de minuit (ex. v0.3.0, v0.6.0).

## Prochaines étapes prévues 📋

### Court terme (v0.19.x)
- [x] **Chantier A3 — API payload préservant la closure** (note vault 126,
      arbitrages 2026-12-30, **livré le 2026-12-31**) : `update_payload`
      API publique remplaçant le `get_mut` low-level (les éditions payload
      ne doivent pas invalider la closure incrémentale ; `get_mut`
      déprécié à la livraison A3, non-breaking). État de la dette perf
      (lot `a2-verify` + re-mesure en protocole alterné, 2026-12-30,
      note vault 126 suite 18.15) : la dette **validation** était réelle et
      **traitée en A3-1 (PR #152)** — `check_invariants` **−18 à −23 %**,
      `try_undirected` **−13 à −15 %** (protocole alterné, constant sur
      les rounds). Les dettes **algos** (`transitive_reduction`,
      `canonical_hash`) ne se sont **pas reproduites** en protocole alterné
      (les arbres s'inversent entre rounds — les comparaisons mono-passage
      inter-temps étaient du bruit) → **A3-2 clos sans changement de code** ;
      `canonical_hash_fast` ~+4-5 % borderline (bande de bruit).
      Leçon actée : claims perf uniquement en protocole alterné
      (A/B/A/B même session). **Livraison A3-3 (PR #154, mergée le
      2026-12-31)** : `Graph::update_payload(id, f)` préserve la closure
      incrémentale (fail-closed sur id inconnu) et `get_mut` est déprécié
      non-breaking (`#[deprecated(since = "0.18.0")]`) ; bench intra-run
      (édition + `validate_new_link`, deux graphes n=600 identiques, même
      session) : **385,65 µs → 42,38 µs, ~9,1× plus rapide (−89 %)** pour
      l'API qui préserve la closure. **Durcissement livré dans la PR #161** (mergée
      le 2026-12-31) : candidat
      cloné, validation atomique de l’identité et des contraintes globales,
      rollback strict et `PayloadUpdateError` ; chemin rapide intégré sur
      closure fraîche, validation complète sinon et pour les contraintes
      externes. Nouveau bench intra-run : **192,79 µs → 21,458 µs, ~9,0×
      plus rapide (−88,9 %)**.
      **Révision de l’API (v0.19.0) :** `Graph::update_payload(id,
      deep_clone, f)` exige désormais un callback de copie profonde
      indépendante explicite et ne suppose plus que `N: Clone` est profond ;
      cela remplace le contrat de clone implicite ci-dessus et constitue un
      changement breaking pre-1.0.
- [ ] Stabiliser l'API publique en vue de la v1.0
- [ ] Audit de sécurité complet avant v1.0 — **lots A, B et C résolus**
      (v0.14.0 + PR #18) : 11 alertes corrigées dans les lots A+B ;
      alerte #4 (injection XML dans `to_graphml`) et alerte #6
      (`transitive_reduction` exponentielle, désormais polynomiale et
      ~28 % plus rapide) corrigées dans le lot C ; alerte #5 (`to_dot`)
      dismissed en faux positif ; issue #15 (`Deserialize` validant)
      fermée en « not planned » — décision de design à re-arbitrer avant
      v1.0 si besoin
- [x] Quick wins du milestone v1 (issues GitHub) — *clos en v0.17.0 :
      deny.toml allow-list stricte + pin criterion documenté (PR #58,
      #3/#5 closes) ; migration ab_glyph → skrifa, RUSTSEC-2026-0192
      résolu (PR #59, #4 close)*
- [ ] Ajouter des exemples d'import pour les domaines cibles (voir ci-dessous)

### Avant la prise de contact publique (emails rédigés, rien envoyé)
- [ ] Recherche de performance approfondie de toute la chaîne (build →
      validation → query → export, y compris dans l'environnement Binder)
- [ ] Sets de données connectables à la démo, bornés en taille/complexité
      (décision du 2026-12-20 — voir note 60 du vault)

### Moyen terme (v0.17+ → v1.0)
- [ ] **v1.0.0** quand l'API sera jugée stable — SemVer strict à partir de
      là, après l'audit de sécurité
- [ ] Intégration continue avec grit-rs (ré-export rétrocompatible)
- [ ] Suite de benchmarks complète vs petgraph/daggy/rustworkx
      (benchmarks cross-librairies build/query déjà faits à l'époque
      v0.10/v0.11 — étendre à plus d'opérations)
- [ ] Phase 2 KM (tags, vue graphe locale, mentions non liées) — issue #6
- [x] Routeur d'import généralisé (detect & dispatch) — issue #7. *Complet :
      `Graph::classify_constraints` + `auto_from_*` (dispatch
      Multitree/Dag) + `routed_from_*` (données cycliques routées vers
      petgraph, feature `petgraph-compat`)*
- [ ] Bindings Python (PyO3/maturin) : coût analysé le 2026-12-20, reporté —
      à revisiter après la v1.0

### Comparatif bibliothèques — lacunes restantes (audit 2026-12-21)

Croisement de mirt master (106 fn publiques) avec petgraph 0.8 (vérifié
dans le registry cargo), networkx 3.x, igraph et rustworkx. 11 mécanismes
de l'audit du 2026-12-20 sont désormais livrés (`remove_node`,
`dag_longest_path`, `topological_generations`, closure transitive, tri
topo lexicographique, `edge_weight_mut`, exports DOT/GraphML/JSON…).
Lacunes restantes, par priorité :

- [x] **Centralité de betweenness** (Brandes O(V·E)) — lacune n°1 vs
      networkx/igraph ; petgraph ne l'a pas non plus → différenciant.
      Sert le KM (hubs) et les réseaux IP (goulots). *Fait : module
      `centrality` (`betweenness_centrality` + `_normalized`, property-testé
      vs implémentation naïve)*
- [x] **Détection de communautés** (Louvain) — flagship networkx/igraph ;
      prospectives KM Phase 2. *Partie 1 faite : score `modularity`
      (module `community`, projection non orientée) ; Louvain lui-même
      prévu* — issue #40, milestone v0.19.0 planifié — livré en avance en
      v0.17.0. *Fait :
      `label_propagation_communities` (Raghavan 2007) +
      `louvain_communities` (Blondel 2008, déplacements locaux +
      agrégation sur la projection non orientée partagée), déterministes
      pour une graine donnée, partitions compatibles avec `modularity` ;
      vérifiés sur l'optimum « deux triangles » (Q = 5/14) et
      property-testés*
- [x] **Documenter la surface `petgraph-compat`** — *fait le 2026-12-22,
      resserré le 2026-12-26 : [docs/petgraph-compat.fr.md](petgraph-compat.fr.md)
      (+ EN), vérifié par compilation **et exécution** contre petgraph 0.8.3.
      Les affirmations sur `&Graph` direct couvrent les algorithmes orientés
      (tri topologique, SCC, accessibilité, dominateurs, plus courts chemins,
      export DOT…) ; les algorithmes non orientés utilisent la vue validée
      ci-dessous. Max flow, isomorphisme VF2 etc. nécessitent encore des
      impls de traits supplémentaires (`NodeCompactIndexable`,
      `GetAdjacencyMatrix`, machinerie d'index d'arêtes) — l'ancienne
      affirmation « tous les algorithmes petgraph » était inexacte et a été
      corrigée (rustdoc du module, Cargo.toml, READMEs)*
- [x] **Déterminisme des itérateurs + matrice CI cochée (MR 1–2,
      2026-12-26)** — *ordre canonique trié sur les itérateurs
      `petgraph-compat` (PR #62 : flake `greedy_matching` corrigé,
      100/100 répétitions ; coût mesuré +~9-10 % sur le seul chemin
      compat, chemin natif inchangé — voir benchmarks.fr.md) ; job CI
      `test / checked features` + garde anti-zéro-test + contrôle requis
      au ruleset « Main Protected » (PR #63 : les suites cfg-gatées
      io/graphml/model/petgraph_compat/undirected tournent enfin en CI)*
- [x] **Vue petgraph non orientée fail-closed** — *ajoutée le 2026-12-26
      (Unreleased) : `Graph::try_undirected()` + `UndirectedError`, basée sur
      `UndirectedAdaptor` ; validation des ids compacts `0..n`, de la
      cohérence adjacences/poids et du graphe simple avant les algorithmes ;
      tests différentiels contre des références `Undirected` natives (64
      graphes à quatre nœuds exhaustifs, cas seedés 5/6 nœuds) et benchmark
      Criterion de validation. `Graph::try_undirected_compacted()` (Unreleased)
      couvre les ids à trous via une copie compactée et des maps d'ids
      bidirectionnelles ; la vue personnalisée zero-copy pour ids à trous
      reste reportée à un ré-arbitrage avant la 1.0.*
- [x] **Classifieur public brut et conversions possédées mappées** — *livré
      (Unreleased, mergé sur master) : `classify_raw_structure`
      (`src/model.rs`, exporté depuis la racine du crate), plus
      `from_petgraph` / `to_petgraph` / `project_petgraph` avec `IdMap`
      (`src/conversion.rs`), construction fail-closed, poids préservés et
      rapport des arêtes frontières ; tests dans `tests/raw_classifier.rs`
      et `tests/conversion.rs`.
      `petgraph::StableGraph` et les multi-arêtes natives restent hors scope.*
- [x] **Centralités de closeness / harmonique** — complètent la betweenness
      livrée ; issue #38, milestone v0.17.0. *Fait : `closeness_centrality`
      (scaling Wasserman–Faust « improved »), `harmonic_centrality`,
      `degree_centrality` + `in_`/`out_degree_centrality`, sémantique
      entrante, property-testées vs référence naïve all-pairs ; eigenvector
      volontairement écartée (adjacence de DAG nilpotente)*
- [x] k-core / degeneracy + coefficient de clustering — petits, classiques —
      issue #39, milestone v0.18.0 planifié — livré en avance en v0.17.0.
      *Fait : helper de projection non
      orientée partagé (`src/projection.rs`, refactor de
      `community::modularity` inclus), nouveau module `structure` avec
      `core_number` (élimination par degré min + tas paresseux),
      `degeneracy`, `clustering_coefficient`, `transitivity` ;
      property-testés vs pruning naïf / énumération de triplets*
- [x] Énumération & transformations (`count_paths`, `all_topological_sorts`
      à limite configurable, antichaînes, `contract_nodes`, union
      ensembliste) — issue #41, milestone v0.20.0 planifié — livré en avance
      en v0.17.0. *Fait : `count_paths`
      (DP O((V+E) log V) tri topologique inclus, saturant), `all_topological_sorts(limit)` (backtracking
      Kahn + garde `LimitExceeded` obligatoire), `is_antichain`,
      **`max_antichain` + `min_chain_cover` (Dilworth via couplage
      biparti maximum + reconstruction de König, property-testés vs force
      brute)**, `contract_nodes` (atomique clone-on-write,
      validé par contraintes, self-loops droppés, doublons ignorés),
      `union` (disjointe, fail-closed), **`intersection` + `difference`
      (sémantique networkx, property-testées)** — *A7 complet*
- [x] Readers — *node-link JSON fait (feature `node-link-json`, module
      `io`, import fail-closed validé) ;* **GraphML fait** (feature
      `graphml`, dépendance optionnelle `quick-xml` selon la politique du
      mainteneur) — issue #42, milestone v0.21.0 planifié — livré en avance
      en v0.17.0
- [ ] Structurel, seulement sur besoin réel : multi-arêtes (petgraph
      `Graph` les supporte, mirt non), no_std/rayon, GraphMap à clé
      payload, layouts

**jgrapht-rs** (ajouté le 2026-12-22) : le port Rust officiel de JGraphT
(crate `jgrapht` 1.0.2 + `jgrapht-io`, par d-michail, créé en 2026-10)
couvre la plupart des lacunes algorithmiques ci-dessus (centralités,
k-core, clustering, label propagation, modularité, LCA, closure
transitive, readers) mais aucun des différenciateurs cœur de mirt
(contrainte multitree strict anti-diamant, `Graph<C: Constraints>`,
`DateRooted`, modules date/entropie, transactions). Licence
EPL-2.0/LGPL-2.1 (vs MIT) et adoption jeune (~300 téléchargements, 2
étoiles) en font un complément et une source d'inspiration pour les
priorités de roadmap — pas une dépendance. Le plan d'intégration est
suivi via les milestones v0.17.0–v0.21.0 (issues #37–#42).

Hors périmètre par design (routeur d'import → petgraph pour le cyclique) :
SCC/condensation/feedback-arc-set sur graphes cycliques. Les nouveaux helpers
de conversion et de projection ne changent pas cette délégation : ils déplacent
des graphes et dérivent des vues validées, sans implémenter SCC ou condensation.

### Domaines cibles d'import (veille 2026-12-20, mise à jour le soir même)

Par facilité d'implémentation :

1. **Vault markdown** (clin/Obsidian/Logseq) → `Dag` de liens `[[...]]` — *fait : exemples `vault_import` + `vault_health`*
2. **Newick** (arbres phylogénétiques) → `Dag` avec hybridation — *fait : exemple `phylo` (v0.12.0)*
3. **Taskwarrior JSON** → tâches avec dépendances natives — *prévu*
4. **Gramps** `.gramps` XML / `.gpkg` SQLite → `Dag` généalogique — *PoC validé, exemple prévu*
5. **schema.org JSON-LD** (curricula) → `Dag` de prérequis + `dag_longest_path` — *prévu*
6. **GEDCOM 7.0** → standard d'interop généalogique — *prévu*

Voir `docs/domaines.md` pour la carte complète des domaines compatibles.

## Principes directeurs

- **Bibliothèque généraliste** : mirt-core ne contient pas de logique métier.
  Les règles domaine vont dans des combinateurs opt-in (`DateRooted<C>`).
- **Contraintes structurelles pures** : `Multitree` (strict) et `Dag` sont les
  seules contraintes de base. Tout le reste est composition.
- **Performance** : chaque algorithme doit être comparé à petgraph/daggy/rustworkx.
- **Documentation scientifique** : les algorithmes citent leurs sources (CHI'94,
  Cormen, Cooper-Harvey-Kennedy, etc.).
- **Zéro unsafe** : `unsafe_code = "forbid"` dans les lints.
