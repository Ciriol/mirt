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
mirt-core = { version = "0.16", features = ["petgraph-compat"] }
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
stables et les trous laissés par `remove_node` sont respectés).

Sur `&Graph` : `IntoNeighbors`, `IntoNeighborsDirected`,
`IntoNodeIdentifiers`, `IntoNodeReferences`, `IntoEdgeReferences`
(requiert `E: Copy`).

Les ids de nœuds sont le `Ix` de mirt (défaut `i64`), **pas** le
`NodeIndex` de petgraph.

## Algorithmes vérifiés fonctionnels (petgraph 0.8.3)

Vérifiés le 2026-12-22 en compilant **et en exécutant** chaque algorithme
sur un `Graph<Dag>` (check compilation + exécution, pas simple inspection
des traits) :

| Algorithme | Notes |
|---|---|
| `toposort` | ordre parent-avant-enfant |
| `is_cyclic_directed` / `is_cyclic_undirected` | toujours `false` en orienté (acyclique par construction) ; la *projection non orientée* peut contenir des cycles |
| `has_path_connecting` | accessibilité |
| `tarjan_scc`, `kosaraju_scc`, `scc` | trivialement une SCC par nœud sur graphe acyclique |
| `is_bipartite_undirected` | sémantique non orientée |
| `dominators::simple_fast` | mirt a aussi son propre module `dominators` |
| `bridges` | sémantique non orientée ; requiert `E: Copy` |
| `greedy_matching` | sémantique non orientée |
| `petgraph::dot::Dot` | export DOT (voir aussi `to_dot()` de mirt) |

## Non disponible sur `&Graph` aujourd'hui

Vérifié contre les sources petgraph 0.8.3 et par tests de compilation — ces
algorithmes requièrent des traits visiteur que mirt n'implémente pas encore :

| Trait manquant | Algorithmes bloqués | Effort pour débloquer |
|---|---|---|
| `IntoEdges` / `IntoEdgesDirected` | `dijkstra`, `bidirectional_dijkstra`, `astar`, `bellman_ford`, `find_negative_cycle`, `spfa`, `floyd_warshall`, `johnson`, `k_shortest_path`, `ford_fulkerson`, `dinics`, `min_spanning_tree` (+ `_prim`), `maximum_matching`, `dsatur_coloring`, `articulation_points`, `page_rank` | moyen : types itérateurs d'arêtes à écrire |
| `NodeCount` | `all_simple_paths`, `page_rank`, `bellman_ford`, `k_shortest_path`… | trivial (`all_ids().len()`) |
| `NodeCompactIndexable` | `floyd_warshall`, `connected_components`… | trivial (`is_compact()` + `NodeIndexable` existant) |
| `GetAdjacencyMatrix` | `maximal_cliques` | moyen |
| `NodeId: GraphIndex` | `is_isomorphic` (famille VF2), `greedy_feedback_arc_set` | bloqué par design : `GraphIndex` de petgraph n'est implémenté que pour ses propres `NodeIndex`/`EdgeIndex` |

Également conditionnés à des features petgraph que mirt n'active pas :
`parallel_johnson` et `parallel_page_rank` (feature `rayon` de petgraph),
`steiner_tree` (feature `stable_graph`). `condensation` prend un `Graph`
petgraph **par valeur** (pas basé sur les traits visiteur) — construire une
copie petgraph si besoin.

Pour les plus courts chemins pondérés sur graphes mirt, utiliser le module
`shortest_path` de mirt (`dijkstra`, `astar`, `dag_longest_path*`), qui
fonctionne directement sur `Graph` sans la feature compat.

## Précautions

- **Sémantique orientée** : les graphes mirt sont orientés ; les algorithmes
  à sémantique non orientée (`bridges`, `greedy_matching`,
  `is_bipartite_undirected`, `is_cyclic_undirected`) opèrent sur la
  projection non orientée.
- **Acyclique par construction** : les algorithmes SCC/détection de cycles
  renvoient toujours la réponse triviale sur un graphe mirt valide — ils
  servent surtout sur des données importées avant validation (voir le
  routeur d'import, issue #7).
- `E: Copy` est requis pour les algorithmes consommant des références
  d'arêtes (`bridges`, `Dot` avec labels d'arêtes…).

## Voir aussi

- [`src/petgraph_compat.rs`](../src/petgraph_compat.rs) — l'implémentation
  et ses tests unitaires
- [Comparatif bibliothèques — lacunes restantes](roadmap.fr.md#comparatif-bibliothèques--lacunes-restantes-audit-2026-12-21)
  — où cette surface s'inscrit dans la feuille de route
