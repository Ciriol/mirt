# petgraph-compat — l'écosystème d'algorithmes petgraph sur `&Graph`

🇬🇧 [English version](petgraph-compat.md)

La feature optionnelle `petgraph-compat` (dépendance : `petgraph` 0.8)
implémente les traits `visit` de petgraph pour les graphes mirt, si bien
qu'une sélection d'algorithmes petgraph s'exécute **directement sur
`&Graph<C, N, E, Ix>`** — tandis que le paramètre de type `Constraints`
garantit toujours les invariants structurels (pas de cycles, pas de
diamants) à la construction.

```toml
[dependencies]
mirt-core = { version = "0.17", features = ["petgraph-compat"] }
```

```rust
use mirt_core::model::{Graph, Node};
use petgraph::algo::{has_path_connecting, toposort};

let mut g: Graph = Graph::new();
g.add_node(Node::new(1, "a"));
g.add_node(Node::new(2, "b"));
g.link(1, 2).unwrap();

assert!(has_path_connecting(&g, 1, 2, None));
let order = toposort(&g, None).unwrap();
```

## Traits implémentés

Sur `Graph` (possédé) : `GraphBase`, `Data`, `GraphProp` (orienté),
`Visitable`, `NodeIndexable` (`node_bound()` = id max + 1, donc les ids
stables et les trous laissés par `remove_node` sont respectés), `NodeCount`.

Sur `&Graph` : `IntoNeighbors`, `IntoNeighborsDirected`,
`IntoNodeIdentifiers`, `IntoNodeReferences`, `IntoEdgeReferences`,
`IntoEdges`, `IntoEdgesDirected` (les traits d'arêtes requièrent `E: Copy`).

Les ids de nœuds sont le `Ix` de mirt (défaut `i64`), **pas** le
`NodeIndex` de petgraph.

## Vérifiés fonctionnels sur tout graphe mirt (petgraph 0.8.3)

Vérifiés le 2026-12-22 en compilant **et en exécutant** chaque algorithme
sur un `Graph<Dag>` avec des **ids 1-based à trous** (la convention mirt —
ids stables, trous autorisés), avec assertions de correction. Contrepartie
exécutable : `tests/petgraph_compat.rs`.

**Périmètre du « vérifié » (resserré le 2026-12-26) : algorithmes orientés
uniquement.** `&Graph` n'expose que les voisins **sortants** via
`IntoNeighbors` ; les algorithmes à sémantique *non orientée* ne voient donc
pas une vraie projection non orientée et leurs résultats pouvaient dépendre
de l'ordre d'itération. Ils sont listés séparément ci-dessous et **ne sont
pas** couverts par la mention « vérifié » tant que la vue non orientée
dédiée n'est pas livrée.

| Algorithme | Notes |
|---|---|
| `toposort` | ordre parent-avant-enfant |
| `is_cyclic_directed` | toujours `false` sur un graphe mirt valide (acyclique par construction) |
| `has_path_connecting` | accessibilité, orientée |
| `tarjan_scc`, `kosaraju_scc` | trivialement une SCC par nœud sur graphe acyclique |
| `dominators::simple_fast` | mirt a aussi son propre module `dominators` |
| `all_simple_paths` | requiert `NodeCount` (ajouté le 2026-12-22) |
| `dijkstra`, `bidirectional_dijkstra`, `astar` | basés sur hash maps, sûrs avec trous |
| `bellman_ford`, `find_negative_cycle` | indexés par `node_bound`, sûrs avec trous ; `bellman_ford` requiert `E: FloatMeasure` (poids `f64` par ex.) |
| `spfa` | indexé par `node_bound`, sûr avec trous |
| `johnson` | **plus courts chemins all-pairs**, indexé par `node_bound`, sûr avec trous |
| `petgraph::dot::Dot` | export DOT (voir aussi `to_dot()` de mirt) |

### Sémantique non orientée — non vérifiés sur `&Graph` (vue dédiée en attente)

Ces algorithmes compilent et s'exécutent sur `&Graph`, mais ils traitent
l'entrée **comme si elle était non orientée** alors qu'`IntoNeighbors` ne
fournit que les voisins **sortants**. Le résultat n'est donc pas un vrai
calcul non orienté et pouvait historiquement dépendre de l'ordre d'itération
des `HashMap` (un flake de `greedy_matching` a été reproduit sur v0.17.0).
Ils sont testés en fumée dans `tests/petgraph_compat.rs` mais **retirés de la
table « vérifiés »** tant qu'une vue non orientée fail-closed dédiée (prévue)
ne fournira pas une sémantique correcte avec tests différentiels contre une
référence `petgraph::Graph<_, _, Undirected>` :

| Algorithme | Statut |
|---|---|
| `is_cyclic_undirected`, `is_bipartite_undirected` | sémantique non orientée — non vérifié sur `&Graph` |
| `bridges` | sémantique non orientée ; requiert `E: Copy` — non vérifié |
| `greedy_matching`, `maximum_matching` | sémantique non orientée — non vérifiés |
| `dsatur_coloring` | sémantique non orientée — non vérifié |
| `min_spanning_tree`, `min_spanning_tree_prim` | sémantique non orientée — non vérifiés |
| `articulation_points` | sémantique non orientée **et** ids compacts requis — non vérifié |

## Contrat d'ordre des itérateurs (déterminisme, depuis le 2026-12-26)

Tous les itérateurs exposés sur `&Graph` produisent leurs éléments dans un
**ordre trié canonique**, indépendant de l'ordre d'insertion et de la graine
`HashMap` propre à chaque processus :

- `node_identifiers()`, `node_references()` : id de nœud croissant ;
- `edge_references()` : `(source, target)` lexicographique ;
- `neighbors(a)`, `neighbors_directed(a, Outgoing)` : id enfant croissant ;
  `neighbors_directed(a, Incoming)` : id parent croissant ;
- `edges(a)`, `edges_directed(a, Outgoing)` : cible croissante ;
  `edges_directed(a, Incoming)` : source croissante.

Cela rend déterministes entre processus les algorithmes orientés qui
énumèrent nœuds/voisins. Le contrat couvre **uniquement les itérateurs de
mirt** — les `HashMap` internes de petgraph ne sont pas triées.
`UndirectedAdaptor` de petgraph chaîne les voisins/arêtes `Incoming` puis
`Outgoing`, chaque moitié suivant l'ordre ci-dessus. Contrepartie exécutable :
`iterator_order_contract_canonical` dans `tests/petgraph_compat.rs`.

## Requiert des ids compacts (0..n) — piège documenté

Ces algorithmes allouent par `node_count()` et indexent par `to_index()` :
ils ne sont corrects que lorsque les ids sont exactement `0..n` (par ex.
après [`compact_ids()`](../src/model.rs)), et **peuvent paniquer sinon**
(index hors limites). C'est le même piège que petgraph a avec son propre
`StableGraph`. Vérifiés fonctionnels sur graphe compact
(`tests/petgraph_compat.rs`) :

| Algorithme | Notes |
|---|---|
| `page_rank` | vecteur de rangs indexé par `to_index` |
| `k_shortest_path` | vecteur compteur indexé par `to_index` |
| `articulation_points` | **aussi sémantique non orientée** — voir la section ci-dessus ; ids compacts requis, non vérifié |

## Non disponible sur `&Graph` (délibéré ou hors scope)

| Raison | Algorithmes | Décision |
|---|---|---|
| Marker `NodeCompactIndexable` | `connected_components`, `floyd_warshall` | **Délibérément non implémenté** : les ids mirt sont stables avec trous, et petgraph exclut lui-même son `StableGraph` à trous de ce marker — l'implémenter ferait paniquer `floyd_warshall` sur graphes non compacts. Utiliser `johnson` pour les plus courts chemins all-pairs. |
| `NodeId: GraphIndex` | `is_isomorphic` (famille VF2), `greedy_feedback_arc_set` | Bloqué par design : `GraphIndex` de petgraph n'existe que pour ses propres `NodeIndex`/`EdgeIndex`. |
| `GetAdjacencyMatrix` | `maximal_cliques` | Hors scope sauf besoin réel émergent. |
| `EdgeCount` / `EdgeIndexable` / `DataMap` | `ford_fulkerson`, `dinics` (flot max) | Machinerie d'index d'arêtes absente de mirt ; hors scope sauf besoin réel émergent. |
| Features petgraph | `parallel_johnson`, `parallel_page_rank` (`rayon`), `steiner_tree` (`stable_graph`) | Features petgraph que mirt n'active pas (pas de dépendance sans justification, cf. AGENTS.md). |
| API par valeur | `condensation` | Prend un `Graph` petgraph **par valeur** (pas basé sur les traits visiteur) — construire une copie petgraph si besoin. |

Pour les plus courts chemins pondérés sur graphes mirt, le module
`shortest_path` de mirt (`dijkstra`, `astar`, `dag_longest_path*`) fonctionne
aussi directement sur `Graph` sans la feature compat — les variantes
petgraph-compat et les natives se recouvrent par design ; choisir l'une ou
l'autre.

## Précautions

- **Sémantique orientée** : les graphes mirt sont orientés et
  `IntoNeighbors` ne fournit que les voisins **sortants**. Les algorithmes à
  sémantique non orientée (`bridges`, `greedy_matching`, `maximum_matching`,
  `is_bipartite_undirected`, `is_cyclic_undirected`, `dsatur_coloring`,
  `min_spanning_tree`, `articulation_points`) n'opèrent **pas** sur une vraie
  projection non orientée sur `&Graph` — voir la section dédiée ci-dessus ;
  une vue non orientée fail-closed est prévue.
- **Acyclique par construction** : les algorithmes SCC/détection de cycles
  renvoient toujours la réponse triviale sur un graphe mirt valide — ils
  servent surtout sur des données importées avant validation (voir le
  routeur d'import, issue #7).
- `E: Copy` est requis pour les algorithmes consommant des références
  d'arêtes (`bridges`, `Dot` avec labels d'arêtes…).

## Conversions possédées et projections (Unreleased)

Le module `conversion` complète les traits visiteur pour les
`petgraph::Graph` possédés :

- `from_petgraph` et `to_petgraph` convertissent dans les deux sens avec un
  `IdMap` bidirectionnel ; les IDs du payload définissent les IDs mirt et les
  poids sont clonés.
- `project_petgraph` construit une projection induite et retourne les arêtes
  traversantes dans des `BoundaryEdge`, avec leurs extrémités et poids
  d'origine.
- La construction est fail-closed : arêtes parallèles internes, violations de
  contraintes et liens d'adjacence sans poids sont refusés plutôt que perdus
  silencieusement.
- `petgraph::StableGraph` n'est pas encore couvert. Mappings et projections
  sont des instantanés à reconstruire après changement d'IDs ou du graphe
  source.

`classify_raw_structure(nodes, links)` est également public pour une
classification tolérante d'une entrée brute ; il est distinct du chemin
fail-closed de conversion/construction. Voir
[`src/conversion.rs`](../src/conversion.rs) et
[`tests/conversion.rs`](../tests/conversion.rs).

## Voir aussi

- [`src/petgraph_compat.rs`](../src/petgraph_compat.rs) — l'implémentation
  et ses tests unitaires
- [Comparatif bibliothèques — lacunes restantes](roadmap.fr.md#comparatif-bibliothèques--lacunes-restantes-audit-2026-12-21)
  — où cette surface s'inscrit dans la feuille de route
