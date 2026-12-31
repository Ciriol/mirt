# Catalogue des algorithmes 🇫🇷

> 🇫🇷 **Français** · 🇬🇧 [English](../README.md) · retour à l'[index](README.md)
> Chaque algorithme cite sa source dans son doc-comment ; bibliographie complète
> et vérifiée (liens) dans [references.md](references.md).

## Requêtes

- `is_ancestor`, `ancestor_ids`, `descendant_ids`, `root_ids`, `leaf_ids`
- `paths_between` (tous les chemins, tout DAG), `lowest_common_ancestor`
  (singulier, `UniquePath` seulement — renvoie le LCA d'id le plus petit, unique
  seulement à racine unique par composante), `lowest_common_ancestors` (pluriel,
  tout DAG, plusieurs LCA incomparables possibles — arXiv:2511.07965),
  `common_ancestors`
- `depth`, `height`, `subtree_size`

## Manipulation

- `link` / `link_weighted` / `unlink` (validation par `C` à chaque lien)
- `remove_node` (supprime le nœud + ses liens incidents ; ids stables, aucune
  re-validation nécessaire) et `compact_ids` (renumérotation dense `0..n`,
  renvoie l'ancienne carte old -> new) ; `try_compact_ids` (v0.15.0) :
  variante stricte qui refuse les graphes incohérents (`ValidationError` sur
  la première incohérence) au lieu de renuméroter silencieusement
- `GraphBuilder` (v0.15.0) : construction par lot déclarative — journal
  d'opérations typées, références avant déclaration permises, validation
  différée **fail-closed** au `build()` (jamais de graphe invalide renvoyé ;
  `BuildError` = index de l'opération fautive + témoin)
- `Graph::transaction()` (v0.15.0) : modifications atomiques par
  clone-on-write — opérations validées sur la copie de travail, `commit()`
  infaillible, `commit_with(validateur)` conditionnel (ex. `validate_global`),
  drop sans commit = rollback
- `duplicate_subtree`, `induced_subtree`, `filter` et sa variante fail-closed
  `try_filter` (refuse les liens sans poids `LinkError::MissingWeight` au lieu
  de leur attribuer `E::default()`),
  `diff_subtrees`, `meld`
  (confluent, Demaine et al. — `UniquePath` seulement)
- `edge_weight_mut` (v0.10.0) : accès mutable au poids d'un lien existant
  (équivalent petgraph, mise à jour en place sans unlink/relink)

## Validation et structure

- `check_invariants` (`UniquePath`), `has_back_edge`, `has_diamond`,
  `topological_order`, `lexicographical_topological_sort` (v0.10.0, ordre
  topologique lexicographique), `topological_generations` (v0.9.0, niveaux
  de Kahn), `transitive_reduction` et sa variante fail-closed
  `try_transitive_reduction` (refuse les liens sans poids
  `LinkError::MissingWeight` au lieu de leur attribuer `E::default()`)
- `validate_new_link` : vérification unitaire « ce lien violerait-il la
  contrainte ? » sans l'ajouter (contrat de `C::check_link`)
- `try_rebuild_closure` : reconstruction fail-closed de la closure
  incrémentale (`desc`/`anc`) — en cas d'erreur, la closure reste périmée
  et l'erreur est renvoyée
- `validate_global` (v0.15.0) : validation du graphe **entier** — structure
  (cohérence clé/charge utile, adjacency symétrique, poids orphelins,
  acyclicité) puis `C::check_global` via le trait `GlobalConstraints`
  (`Multitree` y détecte les diamants) ; erreurs `ValidationError` à témoins
  structurés, ordre déterministe
- `wl_fingerprint` (WL bidirectionnel jusqu'au point fixe) et
  `wl_fingerprint_fast` (exactement 2 rounds) — empreintes invariantes sous
  renumérotation des ids et réordonnancement des enfants dans une même
  implémentation/toolchain. **Ce ne sont pas des formes canoniques ni des
  preuves d'isomorphisme** : la paire C8 alterné / 2×C4 alterné collisionne
  (`tests/hash_wl.rs`). Les valeurs `u64` ne sont ni cryptographiques ni
  persistantes garanties entre toolchains.
- `canonical_form` / `canonical_hash` (graphes non pondérés `E = ()`) —
  canonisation complète par individualisation-raffinement de la représentation
  orientée colorée par `NodeData::label_hash`. `CanonicalForm` compare
  exactement les labels et matrices dans l'ordre canonique ; `canonical_hash`
  retourne un `Result<u64>` qui peut toujours collisionner. Le pire cas est
  exponentiel : le budget par défaut est de 100 M d'unités de travail (états
  de recherche, entrées de signatures de raffinement, comparaisons de
  transpositions, cellules de forme) avec un plafond de 2048 nœuds
  (`MAX_CANONICAL_NODES`, rejeté avant toute allocation dense), et
  `CanonicalError` est retourné sans fallback WL. Les composantes faiblement
  connexes sont canonisées indépendamment puis leurs formes triées, et la
  plus petite cellule non-singleton est individualisée en premier — deux
  décisions invariantes par renumérotation qui réduisent l'explosion
  combinatoire sans la supprimer (pire cas exponentiel incompressible). Les collisions de `label_hash` restent hors
  du contrat, les extrémités pendantes sont ignorées et aucune sérialisation
  stable entre toolchains n'est promise.
- `dfs_sequence_hash` — empreinte structurelle issue d'un parcours DFS,
  invariante sous renumérotation des ids et réordonnancement des enfants

## Chemins pondérés et dominateurs

- `dijkstra`, `astar` (`shortest_path`, Dijkstra 1959 ; Hart-Nilsson-Raphael
  1968) — coûts sur les arêtes via `link_weighted`
- `dag_longest_path` / `dag_longest_path_length` : plus long chemin du DAG en
  O((V+E) log V) (relaxation O(V+E) sur l'ordre topologique + tri de Kahn à
  tas), coûts négatifs admis
  (Cormen ch. 24.5 ; networkx `dag_longest_path` ; JGraphT `DAGShortestPath`)
- `dag_longest_path_weighted` : variante qui lit directement les poids stockés
  (`E: Into<f64>`), sans closure de coût
- `immediate_dominators`, `dominator_chain`, `dominates` (Cooper-Harvey-Kennedy
  2001, itératif sur le reverse post-ordre)

## Centralité de betweenness (module `centrality`)

- `betweenness_centrality` : score brut de chaque nœud — somme, sur toutes
  les paires ordonnées (s, t), de la fraction des plus courts chemins s→t
  passant par le nœud (algorithme de Brandes 2001, O(V·E), non pondéré
  orienté ; sémantique networkx `betweenness_centrality` / igraph
  `betweenness`). Révèle goulots (réseaux) et hubs (KM).
- `betweenness_centrality_normalized` : variante normalisée par
  `(n-1)(n-2)` (défaut networkx pour les graphes orientés).
- Validé par property test contre une implémentation naïve (énumération de
  tous les plus courts chemins) sur des DAG aléatoires seedés.

## Centralités de closeness, harmonique et degré (module `centrality`)

Sémantique **entrante** pour les graphes orientés (distances *depuis* les
autres nœuds *vers* le nœud — défaut networkx pour les graphes orientés) :

- `closeness_centrality` : `((r-1)/s) * ((r-1)/(n-1))` où `r` = nombre de
  nœuds atteignant v (v compris) et `s` = somme de leurs distances à v —
  formule de Wasserman–Faust « improved » qui pénalise les nœuds que seule
  une fraction du graphe atteint (graphes déconnectés). Réf. Sabidussi 1966,
  Wasserman & Faust 1994 ; networkx `closeness_centrality`.
- `harmonic_centrality` : somme des `1/d(u→v)` sur les nœuds u atteignant
  v ; les paires inatteignables contribuent 0 → robuste aux graphes
  déconnectés. Réf. Dekker 2005 ; networkx `harmonic_centrality`.
- `degree_centrality` / `in_degree_centrality` / `out_degree_centrality` :
  degrés normalisés par `n-1` (sémantique networkx orientée). Réf.
  Freeman 1979.
- Complexité O(V·(V+E)) (un BFS sur les parents par nœud) ; validés par
  property tests contre une référence naïve all-pairs (BFS depuis chaque
  source) et contre la map de poids pour les degrés, sur DAG aléatoires
  seedés.
- **Eigenvector centrality volontairement absente** : la matrice
  d'adjacence d'un DAG est nilpotente (valeurs propres toutes nulles) →
  itération de puissance dégénérée, networkx ne converge pas non plus sur
  les DAG.

## Readers (import) — module `io` (features `node-link-json` / `graphml`)

- `from_node_link_json(json, make_payload)` : lecteur du format node-link
  JSON (symétrique de `to_node_link_json`, compatible avec les exports
  networkx `node_link_data` — champs supplémentaires ignorés). **Fail-closed** :
  ids dupliqués rejetés (`NodeLinkError::DuplicateNode`), chaque lien passe
  par `link_weighted` → cycles, diamants (contraintes strictes) et
  extrémités inconnues rejetés (`NodeLinkError::InvalidLink`), aucun graphe
  partiel retourné. Les ids doivent être des entiers non négatifs ; les
  poids ne sont pas portés par ce format (`E::default()`).
- **Construction du payload déléguée** à `make_payload(id, label)` : le
  format stocke des labels opaques (l'export écrit le `Debug` du payload) —
  passer p. ex. `|id, label| Node::new(id, label)` pour le payload par
  défaut (round-trip structurel : ids et liens préservés), ou mapper des
  attributs de données réelles vers votre payload domaine.
- Feature optionnelle `node-link-json` (précédent `petgraph-compat`) pour
  garder le build par défaut sans dépendance de sérialisation ; `serde_json`
  était déjà une dev-dependency, la feature n'ajoute aucun crate à l'arbre.
- Sous la feature `unchecked`, la validation des contraintes est sautée
  (hérité de `link_weighted`) — ne pas utiliser cette feature pour lire des
  entrées non fiables.
- **GraphML** : `from_graphml(xml, make_payload)` (feature `graphml`) —
  reader fail-closed symétrique de `to_graphml`, tolérant aux dialectes
  réels (yEd/Gephi/networkx : ids string mappés vers des ids internes
  séquentiels dans l'ordre de déclaration, préfixes de namespace ignorés,
  éléments/attributs inconnus ignorés, edges avant les nodes, forme
  étendue `<edge></edge>`). `make_payload(internal_id, original_id,
  label)` reçoit l'id original et le label (`<data key="label">`,
  entités XML résolues). Seuls les graphes **dirigés** sont acceptés
  (`edgedefault="undirected"` rejeté — fail-closed, pas d'orientation
  inventée) ; ids dupliqués, attributs manquants, extrémités non
  déclarées et liens violant les contraintes rejetés (`GraphMlError`),
  aucun graphe partiel. Le parser XML (`quick-xml` 0.43, MIT, MSRV 1.86,
  sans features par défaut) est une **dépendance optionnelle** activée
  uniquement par la feature `graphml` — politique de dépendances du
  mainteneur (comme `dates`), justifiée par AGENTS.md via l'issue #42.
- Ré-arbitrage de l'issue #15 pour le chemin reader : les readers valident
  à l'import ; le derive `Deserialize` brut reste non validé pour
  compatibilité (note de sécurité sur `Graph`).
- **Exports (writers)** : `to_node_link_json` et `to_graphml` (symétriques des
  readers ci-dessus) et `to_dot` (v0.9.0, export Graphviz DOT).

## Classification de contraintes & dispatch auto (issue #7)

- `Graph::classify_constraints()` → `ConstraintClass` : classifie la
  structure d'un graphe (y compris incohérent / non validé — lit
  l'adjacence payload) :
  - `Multitree` : ni cycle ni diamant (invariants stricts satisfaits) ;
  - `Dag { diamond: (a, b) }` : acyclique mais avec diamant — témoin :
    paire à deux chemins distincts (règle des ancêtres disjoints, même
    règle que `link_weighted`, ensembles ancêtres-ou-soi en ordre
    topologique) ;
  - `Cyclic { cycle }` : cycle orienté (hors périmètre mirt) — témoin :
    cycle en ordre de liens (Kahn + marche de parents, segment inversé).
  Déterministe (ids croissants). Cross-validé contre la validation
  existante sur DAGs aléatoires seedés.
- `classify_raw_structure(nodes, links)` : équivalent public sur entrée brute,
  sans construire de graphe. Il ajoute les extrémités non déclarées et
  déduplique les ids/liens ; le résultat est déterministe et indépendant de
  l'ordre d'entrée. Cette tolérance diffère de `GraphBuilder`, qui reste
  l'API fail-closed pour construire un graphe validé.
- `auto_from_node_link_json` / `auto_from_graphml` (module `io`, features
  respectives) → `AutoImport` : classifie la structure importée puis
  construit sous les **contraintes les plus larges qui l'acceptent**
  (`Multitree` ou `Dag`) ; une entrée cyclique retourne le cycle témoin
  sans construire de graphe (le routage effectif vers petgraph reste le
  suivi de l'issue #7).
- `routed_from_node_link_json` / `routed_from_graphml` (module `io`,
  features reader + `petgraph-compat`) → `RoutedImport` : **issue #7
  complète** — identique aux `auto_from_*`, mais les données cycliques
  sont routées vers un `petgraph::Graph` (indices séquentiels dans
  l'ordre de déclaration, id mirt dans le payload, extrémités non
  déclarées ajoutées à la volée — comportement de routage documenté,
  doublons toujours rejetés en amont).

## Conversions et projections mappées (module `conversion`, feature `petgraph-compat`)

- `from_petgraph(&petgraph::Graph)` → `(Graph<C>, IdMap)` : conversion
  fail-closed d'un graphe possédé. Les IDs mirt viennent de `NodeData::id()`,
  l'adjacence du payload est reconstruite depuis les arêtes petgraph et les
  poids sont clonés. Cycles, diamants interdits par `C`, ids dupliqués,
  self-loops et arêtes parallèles internes sont refusés sans graphe partiel.
  Annoter `C` dans le type du résultat ou avec un turbofish.
- `to_petgraph(&Graph<C>)` → `(petgraph::Graph, IdMap)` : validation globale
  puis conversion dans l'ordre croissant des IDs. Les arêtes sont lues depuis
  l'adjacence ; un lien sans poids retourne `ConversionError::MissingWeight`
  au lieu d'être perdu ou de recevoir un poids inventé.
- `project_petgraph(&petgraph::Graph, keep)` → `Projection` : projection
  induite sur les nœuds conservés (`keep` est dédupliqué). Les arêtes à une
  extrémité conservée sont retournées dans `boundary_edges` dans les deux
  sens, avec leurs `NodeIndex` d'origine et leur poids ; celles à deux
  extrémités exclues sont omises. Les arêtes parallèles traversantes sont
  toutes conservées dans ce vecteur, mais refusées si elles sont internes.
- `IdMap` : mapping bijectif `NodeIndex ↔ Ix`, avec `mirt_id`,
  `petgraph_index`, `len`, `is_empty` et `iter` trié par index petgraph.
  C'est un instantané à reconstruire après `compact_ids`, `meld` ou tout
  changement d'IDs.
- `MirtConversion` / `PetgraphConversion` : alias des résultats ;
  `ConversionError` structure les erreurs `UnknownNode`, `MissingWeight`,
  `Build` et `Validation`.

Limites de cette première API : `petgraph::Graph` uniquement (pas
`StableGraph`), projections instantanées non mises à jour automatiquement,
et ordre des vecteurs `parents`/`children` non garanti lors d'un round-trip
(comparer les adjacences triées, les `CanonicalForm` ou les empreintes WL selon
le contrat voulu). Le classifieur brut
reste tolérant aux doublons, contrairement à ces conversions fail-closed.

## Énumération & transformations (module `model`)

- `count_paths(from, to)` : nombre de chemins dirigés distincts, comptage
  par programmation dynamique sur ordre topologique, O((V+E) log V) tri
  topologique inclus (Kahn à tas), saturant à
  u64::MAX (les diamants empilés peuvent produire un nombre astronomique de
  chemins). `count_paths(a, a) = 1` (chemin de longueur 0) ; extrémités
  inconnues → 0. À préférer à `paths_between` (énumération potentiellement
  exponentielle) quand seul le compte importe. Property test : égal à
  `paths_between(...).len()` sur toutes les paires de DAG aléatoires.
- `all_topological_sorts(limit)` : tous les ordres topologiques par
  backtracking sur l'algorithme de Kahn, **garde `limit` obligatoire**
  (`TopologicalSortsError::LimitExceeded` dès qu'un (limit+1)-ème ordre
  existerait — le nombre d'ordres peut être exponentiel, k! pour une
  antichaîne de k nœuds). Énumération déterministe (id croissant). Graphe
  vide = exactement un ordre (vide).
- `is_antichain(nodes)` : vérifie qu'aucun couple de nœuds du sous-ensemble
  n'est comparable (O(k²) requêtes d'accessibilité) ; ids inconnus → false,
  doublons ignorés.
- `max_antichain()` : **plus grande antichaîne** du poset induit par
  l'accessibilité — théorème de **Dilworth** : taille = n − m où m est le
  coupling maximum sur le graphe biparti de comparabilité (fermeture
  transitive stricte), antichaîne reconstruite par la coupe minimum de
  **König** (atteignabilité alternée depuis les sommets gauche non couplés).
  Coupling de Kuhn déterministe (ids croissants) ; ids triés en sortie.
  Complexité O(n·(n+e) + n·m_c) où m_c = nombre de paires comparables.
  Réf : Dilworth (1950), Ann. Math. 51(1), 161–166.
- `min_chain_cover()` : **partition en chaînes minimum** (dual de Dilworth,
  même couplage) — chaque chaîne est ordonnée par accessibilité, les
  chaînes sont ordonnées par premier élément. Les deux comptes sont égaux
  (dualité vérifiée par property tests).
- `contract_nodes(keep, merge)` : contraction de `merge` dans `keep` —
  arêtes redirigées (poids préservés), arêtes keep↔merge droppées
  (self-loops), doublons ignorés (poids non sommés), payload de `keep`
  conservé. **Atomique** (clone-on-write) et **validé par les contraintes**
  du graphe : une contraction qui créerait un cycle ou un diamant échoue
  avec `ContractError::InvalidLink` et laisse le graphe inchangé.
- `union(other)` : union **disjointe** (ids disjoints requis, sinon
  `UnionError::NodeIdConflict` — pour les fusions avec renommage voir
  `meld`), liens ré-appliqués avec validation fail-closed
  (`UnionError::InvalidLink`). Complément de `meld`.
- `intersection(other)` / `difference(other)` : nœuds et liens communs /
  nœuds de self absents d'other (liens pendants droppés) — sémantique
  networkx, payloads et poids clonés depuis `self`, fail-closed via
  `link_weighted` (ne peut échouer que sur inputs incohérents), ordre
  déterministe. L'ensemble des nœuds de self est partitionné en deux
  (leur `union` le reconstruit) ; un lien de self avec au moins une
  extrémité dans other mais absent des liens d'other n'appartient à
  aucun des deux côtés.

## Mesures structurelles sur la projection non orientée (module `structure`)

Toutes ignorent la direction des arêtes (projection non orientée partagée,
`src/projection.rs` — dans un DAG la projection est un graphe simple) :

- `core_number` : numéro de core de chaque nœud (plus grand `k` tel que le
  nœud appartienne au k-core) — élimination par degré minimum avec tas
  paresseux, correction « max avec les voisins déjà retirés » (Batagelj &
  Zaversnik 2003 ; networkx `core_number`).
- `degeneracy` : dégénérescence = numéro de core maximum.
- `clustering_coefficient` : coefficient de clustering local
  `2·T_v / (d_v·(d_v-1))`, nœuds de degré < 2 → 0 (Watts & Strogatz 1998 ;
  networkx `clustering`).
- `transitivity` : transitivité globale `3·#triangles / #triplets
  connectés`, 0 si aucun triplet (networkx `transitivity`).
- Validés par property tests contre des références naïves indépendantes
  (pruning itératif par k pour les cores, énumération de triplets pour les
  triangles) sur DAG aléatoires seedés.

## Communautés (module `community`)

- `modularity(partition)` : score Q de Newman-Girvan d'une partition
  utilisateur, calculé sur la **projection non orientée** du graphe
  (sémantique networkx `modularity` non orienté). Forme communautaire
  Q = Σ_c [ l_c/m − (d_c/2m)² ], O(V+E). Erreurs structurées
  (`ModularityError`) si la partition ne couvre pas exactement l'ensemble
  des nœuds ; graphe sans arêtes → 0.0. Propriétés testées :
  Q(tout-en-un) = 0, Q(singletons) ≤ 0, et property test contre la formule
  en double somme sur des DAG aléatoires seedés.
- `label_propagation_communities(seed)` : détection par propagation
  d'étiquettes (Raghavan et al. 2007) — chaque nœud adopte l'étiquette la
  plus fréquente parmi ses voisins, ordre mélangé seedé, départage par plus
  petite étiquette, arrêt à stabilité ou 100 tours. Déterministe pour une
  graine donnée.
- `louvain_communities(seed)` : détection de Louvain (Blondel et al. 2008) —
  passes de déplacement local maximisant le gain de modularité (formule
  incrémentale exacte), puis agrégation des communautés en super-nœuds
  (graphe pondéré, boucles pour les arêtes internes), jusqu'à ce que
  l'agrégation ne réduise plus le nombre de nœuds. Déterministe pour une
  graine donnée ; ne descend jamais sous le Q des singletons (déplacements
  à gain non négatif).
- Les deux retournent une partition (nœud → communauté) compatible avec
  `modularity`, réétiquetée déterministement 0..K par plus petit membre.
  Validées sur le graphe « deux triangles pontés » (optimum connu
  Q = 5/14 retrouvé pour les graines 1..=5), test de déterminisme, et
  property test Q(Louvain) ≥ Q(singletons) sur DAG aléatoires seedés.

## Génération aléatoire

- `random_multitree` (Frieze & Pegden, arXiv:2110.08876), `random_dag` ;
  variantes fail-closed `try_random_multitree` / `try_random_dag`
  (`RandomGenError` sur paramètres invalides ou n hors de l'espace d'ids
  au lieu de saturer silencieusement)

## Écosystème petgraph (feature `petgraph-compat`)

`&Graph` implémente plusieurs traits `visit` de petgraph ; seuls les
algorithmes dont les bounds sont satisfaits tournent directement sur un
multitree contraint — [surface vérifiée](petgraph-compat.fr.md), avec ses
limites (ids compacts, APIs par valeur, traits manquants). Pour les graphes
possédés, le module `conversion` ajoute les conversions dans les deux sens et
les projections induites avec `IdMap`, décrites ci-dessus.

## Entropie structurelle (module `entropy`, v0.8.0)

Mesures de Shannon H(X) = −Σ p·log2 p (Shannon 1948 — voir
[references.md](references.md)) sur les distributions de degrés du graphe :

- `out_degree_entropy` / `in_degree_entropy` : entropie (bits) des
  distributions de degrés sortants / entrants — 0 pour un graphe régulier,
  max pour une distribution uniforme
- `normalized_in_degree_entropy` : H divisé par log2(n), entre 0 et 1 —
  comparable entre graphes de tailles différentes
- `random_walk_entropy_rate(iterations)` : taux d'entropie (bits/étape)
  d'une marche aléatoire sur le graphe, estimé par simulation

## Domaine (payload `Node` par défaut)

- `status` / `backprop` (propagation de complétion), `sort_children`
- module `date` (v0.8.0, derrière la feature optionnelle `dates` depuis
  v0.17.0 — sans elle la dépendance `time` est absente) : parsing/formatage
  strict `YYYY-MM-DD`
  (`parse_date` / `format_date`), dates floues façon GEDCOM/Gramps
  (`DateRange` + `parse_date_flexible` : ABT/BEF/AFT/BET..AND/FROM..TO),
  bornes de journée (`day_bounds` — convention grit : le jour commence à 4 h
  du matin), horodatage local (`today`, `now_timestamp`, `ts_to_local`,
  `format_ts_local`). Depuis la MR 3 du plan P0 puis la MR P1-2, les helpers
  de temps local sont **fail-closed** : `format_date`, `local_offset`,
  `today`, `day_bounds`, `ts_to_local` et `format_ts_local` retournent un
  `Result<_, DateError>` — timestamp hors plage
  (`DateError::InvalidTimestamp`), échec de formatage (`DateError::Format`)
  ou offset local indisponible (`DateError::LocalOffsetUnavailable`, ex.
  hôte sans information de fuseau) sont signalés au lieu de retomber
  silencieusement sur « maintenant », UTC ou une chaîne vide.
  `now_timestamp` reste infaillible (UTC).
  Helper opt-in, sans contrainte structurelle ; la règle
  « un nœud date ne peut pas recevoir de parent » vit dans le combinateur
  `DateRooted<C>` (v0.5.0), disponible dans toutes les configurations
  (`is_date_name` est implémenté sans `time`)

## Performances connues (historique v0.3.0/0.4.0, session 2026-12-18)

Ces mesures datent des v0.3/0.4 et sont conservées pour l'historique ; les
baselines à jour (v0.17.0 + MR 1–4 : closure dormante, `GraphBuilder`,
transactions, vue non orientée fail-closed)
sont dans [benchmarks.md](benchmarks.md). Voir aussi le
[wiki — Benchmarks](https://github.com/Ciriol/mirt/wiki/Benchmarks) :
`validate_new_link` clonait le graphe par lien (~1 ms à n=600 — supprimé en
v0.7.0 au profit de vérifications d'atteignabilité locales),
`transitive_reduction` ~2,9 s et `random_multitree` ~11,7 s
à n=1000 — points chauds suivis dans la [feuille de route](roadmap.md).
