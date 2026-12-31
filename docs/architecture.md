# Architecture et contraintes 🇫🇷

> 🇫🇷 **Français** · 🇬🇧 [English](en/architecture.md) · retour à l'[index](README.md)
> À jour v0.18.0 (2026-12-31).

## `Graph<C: Constraints = Multitree, N = Node, E = (), Ix: IndexType = i64>` (v0.6.0)

Quatre axes de généricité :

- **type d'id de nœud** `Ix: IndexType` (v0.6.0, défaut `i64`) — implémenté pour
  `u16, u32, u64, usize, i16, i32, i64` (`src/index.rs`). Les petits types
  unsigned sont ~12 % plus rapides sur les workloads hashés (cache) :
  `Graph<Multitree, Node<u32>, (), u32>`. La monomorphisation rend le coût du
  type nul en CPU (vérifié par benchmark hyperfine).

- **contraintes** `C` (`src/constraints.rs`) — voir ci-dessous ;
- **payload de nœud** `N: NodeData` — depuis le chantier A2 (Unreleased), le
  trait est réduit à l'identité et au labelling : `id`/`set_id` (requis) et les
  hooks `is_date_node`/`label_hash` (avec défauts). L'adjacence ne vit plus
  dans le payload : elle est stockée dans `Graph::adj` (champ privé) et lue via
  `Graph::children(id)`/`Graph::parents(id)` ; `link`/`unlink` restent les
  seules voies de mutation, donc la validation contrainte reste maître de tout
  changement structurel. `PayloadNode<T>` fournit un wrapper générique prêt à
  l'emploi (payload sans adjacence) ;
- **poids d'arête** `E` (défaut `()`) : stockés dans `Graph.weights`, posés
  via `link_weighted`, lus via `edge_weight`, supprimés par `unlink`, préservés
  par `filter`/`induced_subtree`/`transitive_reduction`.

## Jeux de contraintes

- **`Multitree`** (défaut) : pas de self-loop, pas de cycle, pas de diamant —
  purement structurel. Implémente le marqueur `UniquePath`. Les arbres et les
  forêts sont des cas particuliers : un arbre est un multitree connexe avec une
  seule racine et au plus un parent par nœud ; une forêt est un multitree dont
  les composantes sont des arbres (plusieurs racines autorisées — la connexité
  n'est pas requise, les invariants sont par composante).
- **`Dag`** : acyclicité seule, diamants autorisés (historique façon criss-cross).
- **`DateRooted<C>`** (v0.5.0, opt-in) : ajoute par-dessus `C` la règle grit-rs
  « un nœud de date (`NodeData::is_date_node` → `true`) ne peut pas recevoir de
  parent » — pour le `Node` par défaut, un nom en `YYYY-MM-DD` strict.
  `Graph<DateRooted<Multitree>>` = comportement ≤ 0.4.0.

`validate_new_link`/`link` délèguent les vérifications à `C::check_link`, qui
reçoit le graphe **sans** l'arête tentative (contrat depuis la v0.7.0, commit
`9587b3b` — plus de clone du graphe par lien) et répond « son ajout violerait-il
la contrainte ? » (vérifications de reachability locales) :

```rust
fn check_link<G: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
    g: &Graph<G, N, E, Ix>,
    origin: Ix,
    dest: Ix,
) -> Result<(), LinkError<Ix>>;
```

Le graphe est générique sur `G` pour que les combinateurs (ex. `DateRooted`)
puissent déléguer au jeu enveloppé. Coût nul : monomorphisation statique.

## Bornes `UniquePath`

`lowest_common_ancestor` (singulier), `meld` et `check_invariants` exigent
`where C: UniquePath` : l'unicité de chemin entre nœuds comparables (pas de
diamant, Kirsh CHI'94) est ce qui rend le meld bien défini (Demaine et al.).
`paths_between`, `transitive_reduction`, `duplicate_subtree` restent
disponibles pour tout `C`.

**Précision LCA** : l'unicité de chemin entre nœuds *comparables* ne rend le
LCA unique que si les ancêtres communs sont comparables — cas d'une **racine
unique par composante**. Avec plusieurs racines (une forêt est un multitree
valide), deux nœuds peuvent avoir plusieurs LCA incomparables : dans
`1→3, 1→4, 2→3, 2→4`, 1 et 2 sont tous deux des LCA de 3 et 4. Le singulier
renvoie alors le LCA d'id le plus petit (déterministe).

## LCA en DAG général

`lowest_common_ancestors(a, b) -> Vec<NodeId>` (pluriel) existe pour tout `C` :
ancêtres communs minimaux. En multitree strict à racine unique, c'est le LCA
singulier ; avec plusieurs racines ou en DAG général, plusieurs LCA
incomparables sont possibles — la dichotomie stricte/générale est formalisée par
arXiv:2511.07965.

## Encapsulation (depuis la 0.3.0)

`Graph.nodes` est **privé** : les invariants ne peuvent plus être violés par
mutation directe de la map. Lecture via `nodes()` ; écriture uniquement via
`link`/`unlink`/`add_node` (validés).

## Construction différée, validation globale et transactions (v0.15.0)

Trois modules issus du plan d'intégration « Radiate » (PR #20–#23) :

- **validation globale** — `Graph::validate_global()` (`src/model.rs`) +
  `GlobalConstraints` (`src/constraints.rs`) + `ValidationError`
  (`src/validation.rs`) :
  `Graph::validate_global()` vérifie la structure complète (cohérence
  clé/charge utile, adjacency symétrique, poids dans **les deux sens** —
  poids orphelins *et* liens sans entrée de poids, `MissingWeight` —
  acyclicité) puis délègue à `C::check_global` — `Multitree` y détecte les
  diamants (`find_diamond`), `Dag` se contente de l'acyclicité. Les erreurs
  `ValidationError` portent des **témoins structurés** (nœuds/arêtes fautifs,
  ordre déterministe).
- **`src/builder.rs` — `GraphBuilder<C, N, E, Ix>`** : construction
  déclarative par journal d'opérations typées (`BuildOp`). Les liens peuvent
  référencer des nœuds déclarés plus tard (les nœuds sont appliqués d'abord,
  puis les liens, dans l'ordre du journal). `build()` matérialise le graphe
  via des primitives brutes internes — **sans validation incrémentale par
  lien** pendant l'accumulation — puis garantit la validité par
  `validate_global` avant de renvoyer quoi que ce soit : **fail-closed**, un
  graphe invalide n'est jamais exposé. `BuildError` porte l'index de
  l'opération fautive et le `ValidationError` associé. `build_with_closure`
  reconstruit en outre la closure incrémentale via `try_rebuild_closure`
  (**fail-closed** : validation du graphe d'abord, closure marquée fraîche
  seulement après succès complet — P0 MR 2 ; opt-in, O(V·(V+E)) — voir
  [benchmarks](benchmarks.md)).
- **Politique d'invalidation de la closure (P0 MR 2)** : `add_node`,
  `get_mut`, `unlink`, `remove_node` et `compact_ids` marquent la closure
  **périmée** sans la reconstruire ; les requêtes basculent alors sur la
  reachabilité BFS à la volée. Une closure fraîche ne peut donc jamais
  rester autoritaire sur un graphe désynchronisé (défaut P0 de la revue :
  cycle accepté après bypass `get_mut`). Chantier A3-3 (note vault 126,
  arbitrage #3, durci le 2026-12-31) : dans sa version actuelle,
  `update_payload(id, deep_clone, f)` applique `f` à un **candidat produit par
  `deep_clone`**. Ce callback doit renvoyer une copie indépendante : un
  `Clone` superficiel (`Rc<RefCell<_>>`, `Arc<Mutex<_>>`, etc.) ne garantit pas
  l’atomicité. La méthode vérifie l’identité et les contraintes globales,
  puis committe atomiquement sans invalider la closure. Tout refus renvoie
  `PayloadUpdateError` et restaure strictement nœuds, adjacence, poids et
  closure lorsque le callback respecte ce contrat. Les contraintes intégrées exploitent le certificat de validité
  d’une closure fraîche ; une closure périmée et les contraintes externes
  utilisent `validate_global` complet. `get_mut` reste déprécié (accès
  low-level conservé, dette P1).
- **`src/transaction.rs` — `Graph::transaction()`** : transaction atomique par
  **clone-on-write**. Les opérations (`add_node`, `link`, `link_weighted`,
  `unlink`, `remove_node`) sont validées une par une sur la copie de travail ;
  `commit()` est infaillible, `commit_with(validateur)` n'applique la copie
  que si le validateur l'accepte (ex. `validate_global` — garantie graphe
  entier en plus des vérifications par opération), sinon l'original reste
  strictement inchangé. Drop sans commit = rollback (nœuds, poids, adjacency
  et closure incrémentale préservés). `try_compact_ids()` (variante stricte de
  `compact_ids`) refuse les graphes incohérents (`ValidationError` sur la
  première incohérence trouvée) au lieu de renuméroter silencieusement.

## Modules d'analyse de graphes et imports (v0.16.0–v0.17.0)

Issus du plan d'intégration jgrapht-rs (milestones #37–#42, consommés en
v0.17.0) et de la démo réseaux IP (v0.16.0) — catalogue détaillé dans
[algorithmes.md](algorithmes.md), références dans [references.md](references.md) :

- **`src/centrality.rs`** (v0.16.0 betweenness ; v0.17.0 closeness /
  harmonique / degrés) : betweenness de Brandes O(V·E) non pondéré,
  closeness avec scaling Wasserman–Faust amélioré, harmonique (somme des
  distances inverses, robuste aux graphes déconnectés), degrés normalisés
  par n−1 — sémantique **entrante** pour les graphes orientés (défaut
  networkx). Centralité de vecteur propre **délibérément absente** : la
  matrice d'adjacence d'un DAG est nilpotente (valeurs propres nulles).
- **`src/community.rs`** (v0.16.0 modularité ; v0.17.0 détecteurs) :
  `modularity` (Newman & Girvan 2004) évalue une partition fournie ;
  `label_propagation_communities` (Raghavan et al. 2007) et
  `louvain_communities` (Blondel et al. 2008) détectent des communautés —
  tout est calculé sur la **projection non orientée** (graphe simple dans
  un DAG), déterministe pour une graine donnée.
- **`src/structure.rs`** (v0.17.0) : décomposition **k-core**
  (Batagelj & Zaveršnik 2003), coefficients de **clustering** et
  transitivity (Watts & Strogatz 1998), `count_paths`,
  `all_topological_sorts`, `is_antichain`, `contract_nodes`, `union`,
  `intersection`/`difference` — mesures non orientées (conventions
  networkx/igraph).
- **Paire de Dilworth** (v0.17.0, `src/model.rs`) : `max_antichain` /
  `min_chain_cover` sur le poset induit par la reachabilité.
- **`src/io.rs`** (v0.17.0) : readers **node-link JSON** et **GraphML**
  (features `node-link-json`/`graphml`), `AutoImport` (dispatch
  Multitree/Dag via `classify_constraints`) et `RoutedImport` (données
  cycliques routées vers `petgraph::Graph`, feature `petgraph-compat`) —
  issue #7 close.
- **`src/conversion.rs`** : conversions possédées `from_petgraph` /
  `to_petgraph` / `project_petgraph` avec `IdMap` bidirectionnel,
  fail-closed, poids préservés.
- **Démo CIDR** (v0.16.0) : `examples/cidr_lpm.rs` — longest-prefix match
  sur préfixes IP (agrégats RFC1918), helpers `FromStr`/`subnets()`/
  `summarize()`.

## Interopérabilité petgraph (feature `petgraph-compat`)

Traits `visit` de petgraph sur `&Graph` — surface **vérifiée** (compilation
+ exécution contre petgraph 0.8.3, voir
[petgraph-compat.fr.md](petgraph-compat.fr.md)) :

- algos **orientés** : toposort, SCC, accessibilité, dominateurs, plus
  courts chemins pondérés (dijkstra, astar, bellman_ford, spfa, johnson
  all-pairs — traits visiteur complétés en v0.17.0, PR #43/#44), export DOT ;
- algos **non orientés** : via la vue fail-closed `try_undirected()`
  (Unreleased, MR 3) + helper `try_undirected_compacted()` pour ids à
  trous (MR 4) ;
- hors surface : `NodeCompactIndexable` (connected_components,
  floyd_warshall), VF2, cliques maximales, max flow ;
  `page_rank`/`k_shortest_path` orientés sur graphes compacts uniquement.

## Fiabilisation petgraph-compat (MR 1–4, Unreleased 2026-12-26)

Quatre MR fusionnées sur master le 2026-12-26 (détail et liens PR dans
[roadmap.fr.md](roadmap.fr.md), mesures dans [benchmarks.fr.md](benchmarks.fr.md)) :

- **MR 1** (PR #62) : itérateurs `petgraph-compat` en **ordre canonique
  trié** (déterminisme inter-processus, correctif du flake
  `greedy_matching`, 100/100 répétitions) — coût mesuré +~9-10 % sur ce
  seul chemin, chemin natif inchangé.
- **MR 2** (PR #63) : job CI `test / checked features` + garde
  anti-zéro-test + contrôle requis au ruleset — les suites cfg-gatées
  tournent enfin en CI (aucun impact runtime).
- **MR 3** (PR #64) : `Graph::try_undirected()` + `UndirectedError` — vue
  non orientée **fail-closed** (ids `0..n`, graphe simple, cohérence
  poids/adjacences) avant tout algorithme ; tests différentiels exhaustifs
  contre des références petgraph `Undirected` natives.
- **MR 4** (PR #65) : `Graph::try_undirected_compacted()` +
  `CompactedUndirected` — helper opt-in pour ids stables à trous
  (`remove_node`), maps d'ids bidirectionnelles, témoins d'erreur en ids
  d'origine. Phase 4 (vue zero-copy) reportée à un ré-arbitrage pré-v1.0.
