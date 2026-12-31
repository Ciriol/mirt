# petgraph-compat — petgraph sur `&Graph` et vues non orientées validées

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

Vérifiés en compilant **et en exécutant** chaque algorithme
sur un `Graph<Dag>` avec des **ids 1-based à trous** (la convention mirt —
ids stables, trous autorisés), avec assertions de correction — première
vérification le 2026-12-22, surface revérifiée le 2026-12-26 contre
petgraph 0.8.3 (cf. le doc du module `src/petgraph_compat.rs`) et épinglée
depuis en continu par la contrepartie exécutable `tests/petgraph_compat.rs`
en CI.

**Périmètre du « vérifié » sur `&Graph` : algorithmes orientés uniquement.**
`&Graph` n'expose que les voisins **sortants** via `IntoNeighbors` ; les
algorithmes à sémantique *non orientée* n'y voient donc pas une vraie
projection non orientée. Leur surface vérifiée est la vue fail-closed
`try_undirected()` présentée séparément ci-dessous, pas les appels directs
sur `&Graph`.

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

### Algorithmes non orientés — vérifiés via `try_undirected()`

Appeler ces algorithmes directement sur `&Graph` n'est **pas** un calcul non
orienté vérifié : `IntoNeighbors` ne fournit que les voisins sortants.
Utiliser `Graph::try_undirected()` à la place. Cette méthode retourne
l'`UndirectedAdaptor<&Graph>` **Copy** de petgraph après validation
fail-closed :

```rust
use mirt_core::{Dag, Graph, Node};
use petgraph::algo::{bridges::bridges, maximum_matching};

let mut g: Graph<Dag, Node, ()> = Graph::new();
for id in 0..3 {
    g.add_node(Node::new(id, format!("n{id}")));
}
g.link(0, 1).unwrap();
g.link(1, 2).unwrap();

let view = g.try_undirected().expect("graphe compact, cohérent et simple");
assert_eq!(maximum_matching(view).len(), 1);
assert_eq!(bridges(view).count(), 2);
```

La validation refuse, avec une `UndirectedError` structurée :

- des ids différents de exactement `0..n` (utiliser d'abord `compact_ids()`
  sur une copie, ou [`Graph::try_undirected_compacted()`](#ids-à-trous--try_undirected_compacted)
  ci-dessous) ;
- les ids de nœuds incohérents, adjacences dangling ou asymétriques, poids
  orphelins ou manquants ;
- les boucles sur soi, liens dupliqués et paires de liens réciproques, qui
  se projetteraient sur la même arête non orientée.

La direction n'est ignorée qu'après ces contrôles. Un cycle orienté de
longueur supérieure à deux est accepté si le graphe non orienté normalisé
est simple ; une paire réciproque est refusée. La validation prend un temps
expected **O(V log V + E log E)** et une mémoire temporaire O(V + E), jamais
une allocation O(max_id). Voir [le coût mesuré](benchmarks.fr.md).

| Algorithme | Bornes et limites petgraph | Oracle différentiel dans `tests/undirected.rs` |
|---|---|---|
| `is_cyclic_undirected` | `E: Copy` | Booléen identique à la référence `Undirected` |
| `is_bipartite_undirected` | tout `E` ; **seule la composante du start** | Comparé depuis chaque nœud, donc chaque composante |
| `bridges` | `E: Copy` ; graphe simple requis | Ensembles exacts de paires canoniques |
| `greedy_matching` | tout `E` ; heuristique, cardinalité max non garantie | Matching valide symétrique et sortie répétée déterministe |
| `maximum_matching` | `E: Copy` | Cardinalité de référence, force brute indépendante, validité du matching |
| `dsatur_coloring` | `E: Copy` ; heuristique, pas généralement minimal | Coloration propre et sortie répétée déterministe |
| `min_spanning_tree` (Kruskal) | `N: Clone`, `E: Copy + Clone + PartialOrd` | Même poids total et forêt couvrante minimale valide ; arêtes exactes à poids uniques |
| `min_spanning_tree_prim` | mêmes bornes ; **une seule composante** | Itérateur entièrement consommé ; même poids total sur graphe connexe |
| `articulation_points` | `N: Clone`, `E: Copy + Clone + PartialOrd` | Ensembles exacts d'ids après mapping des index |

`page_rank` et `k_shortest_path` ne font **pas** partie de cette surface de
vue vérifiée : leur usage documenté reste `&Graph` direct avec sémantique
orientée. Le simple fait de compiler sur l'adaptateur ne garantit pas la
sémantique de l'algorithme.

La suite vérifie exhaustivement les 64 graphes simples à quatre nœuds avec
poids distincts puis égaux (128 cas), 24 graphes seedés déterministes à
cinq/six nœuds et des formes limites nommées (vide, singleton, isolats,
chaînes, étoiles, triangles, graphes disjoints, complets et bipartis, cycles
impairs). Elle contrôle aussi l'ordre et les `size_hint` des itérateurs, le
refus structuré des entrées invalides et les ids génériques/poids non-`Copy`
lorsque petgraph les autorise.

### Ids à trous — `try_undirected_compacted()`

`Graph::try_undirected()` refuse les ids stables à trous (par ex. après
`Graph::remove_node`). `Graph::try_undirected_compacted()` est le pendant de
commodité : il clone le graphe, renumérote la copie densément en `0..n`
(`try_compact_ids()` strict — une entrée incohérente est refusée, jamais
silencieusement perdue), exécute la même validation fail-closed et retourne un
`CompactedUndirected` possédant la copie et les maps d'ids. Le graphe
original n'est pas modifié.

```rust
use mirt_core::{Dag, Graph, Node};
use petgraph::algo::bridges::bridges;

let mut g: Graph<Dag, Node, ()> = Graph::new();
for id in 0..4 {
    g.add_node(Node::new(id, format!("n{id}")));
}
g.link(0, 1).unwrap();
g.link(1, 2).unwrap();
g.link(2, 3).unwrap();
g.remove_node(1).unwrap(); // trou : ids {0, 2, 3}

assert!(g.try_undirected().is_err()); // ids à trous refusés
let compacted = g.try_undirected_compacted().expect("copie valide");
let view = compacted.view(); // UndirectedAdaptor sur la copie compactée
assert_eq!(bridges(view).count(), 1);
// Remapper les résultats vers les ids d'origine :
assert_eq!(compacted.to_original(1), Some(2));
```

- `view()` est infaillible : la validation a eu lieu à la construction et la
  copie interne n'est jamais exposée mutablement. L'adaptateur est `Copy` —
  le lier une fois et le réutiliser.
- `to_original(compact)` / `to_compact(original)` remappent dans les deux
  sens ; `id_map()` expose la map original → compact (même contrat que
  `compact_ids()`) ; `compacted_graph()` donne un accès en lecture à la copie.
- Les témoins d'erreur restent dans l'espace d'ids **original** : la structure
  est validée avant tout renumérotage.
- Coût : validation de structure + un clone complet + renumérotage + une
  seconde validation complète de la copie — expected O(V log V + E log E),
  mémoire temporaire O(V + E) ; requiert `N: Clone` et `E: Clone`.
- Testé différentiellement dans `tests/undirected.rs` : fixture à trous contre
  une référence `Undirected` native (bridges, points d'articulation,
  matchings, DSATUR, Kruskal, cycle/biparti), témoins de refus en ids
  d'origine, ids génériques, poids `Clone` non-`Copy`, entrées compactes et
  vides.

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

## Les ids de nœuds doivent être représentables comme index `usize` (F5, 2026-12-28)

Un id signé négatif **wrappe** à l'élargissement (`-5i64 as usize` est énorme)
et un id trop grand pour la plateforme **tronque** : les algorithmes indexés
par nœud (`tarjan_scc`, `is_cyclic_undirected`, `bellman_ford`, `spfa`,
`johnson`, `min_spanning_tree`, matchings, …) allouent par `node_bound()` et
indexent par `to_index()`, et paniquaient au fond de petgraph avec une erreur
d'allocation/bounds opaque — atteignable via l'API publique
(`add_node(Node::new(-5, …))` puis `tarjan_scc(&g)`).

Depuis le fix F5 (note de backlog 119, arbitrage « validateur + fail-fast ») :

- l'impl `NodeIndexable` **échoue immédiatement avec un message lisible** sur
  les ids non représentables — le trait n'a pas de canal d'erreur, c'est une
  violation de contrat documentée, pas une erreur récupérable ;
- `Graph::check_petgraph_node_ids()` (+ `PetgraphNodeIdError`) valide tout le
  graphe en amont, avec un witness déterministe (premier id fautif en ordre
  croissant), pour *traiter* la violation au lieu de paniquer ;
- `IndexType::is_representable_as_index()` est le prédicat round-trip
  sous-jacent (`from_usize(to_usize(self)) == self`) ;
- `node_bound()` panique aussi lisiblement quand `max_id + 1` déborde `usize`.

Seule la **représentabilité** est vérifiée ici — les ids à trous sont acceptés
(voir la section ids compacts ci-dessous pour l'exigence plus stricte de
certains algorithmes). Les algorithmes qui n'appellent jamais
`node_bound`/`to_index` (`kosaraju_scc`, `toposort`, `dijkstra`,
`has_path_connecting`, …) cléent leurs maps par id de nœud et continuent de
fonctionner sur tous les ids. Probes phase-0 :
`tests/p0_petgraph_node_ids.rs`.

## Requiert des ids compacts (0..n) — piège sur `&Graph` direct

`page_rank`, `k_shortest_path` et un appel direct
`articulation_points(&graph)` allouent par `node_count()` et indexent par
`to_index()` : ils exigent des ids exactement `0..n` (par ex. après
[`compact_ids()`](../src/model.rs)) et **peuvent paniquer sur des trous**
(index hors limites). C'est le même piège que petgraph a avec son propre
`StableGraph`.

| Algorithme sur `&Graph` direct | Statut |
|---|---|
| `page_rank` | Orienté ; vérifié sur graphe compact |
| `k_shortest_path` | Orienté ; vérifié sur graphe compact |
| `articulation_points` | Compile mais **n'est pas un calcul non orienté valide** sur `&Graph` ; peut paniquer sur des trous — utiliser la vue ci-dessous |

Les algorithmes indexés par nœud sur la vue non orientée, dont
`articulation_points`, sont protégés par `try_undirected()` : les ids non
compacts et les graphes non simples sont refusés avant tout algorithme.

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
  sémantique non orientée doivent utiliser `Graph::try_undirected()` ; les
  appels directs sur `&Graph` ne constituent pas une projection non orientée
  vérifiée. Un algorithme orienté qui compile sur l'adaptateur non orienté
  n'est pas pour autant sémantiquement valide.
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
  silencieusement. Les ids de payload non représentables comme index de nœud
  petgraph (négatifs ou trop grands pour `usize`) sont refusés par
  `from_petgraph`/`project_petgraph` (`ConversionError::PetgraphNodeId`,
  seuls les nœuds gardés sont vérifiés dans les projections) ;
  `to_petgraph` n'est pas concerné (indices de sortie denses, ids mirt
  uniquement dans les payloads/`IdMap`).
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
