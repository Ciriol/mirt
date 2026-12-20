# Catalogue des algorithmes 🇫🇷

> 🇫🇷 **Français** · 🇬🇧 [English](../README.md) · retour à l'[index](README.md)
> Chaque algorithme cite sa source dans son doc-comment ; bibliographie complète
> et vérifiée (liens) dans [references.md](references.md).

## Requêtes

- `is_ancestor`, `ancestor_ids`, `descendant_ids`, `root_ids`, `leaf_ids`
- `paths_between` (tous les chemins, tout DAG), `lowest_common_ancestor`
  (singulier, `UniquePath` seulement), `lowest_common_ancestors` (pluriel, tout
  DAG — arXiv:2511.07965), `common_ancestors`
- `depth`, `height`, `subtree_size`

## Manipulation

- `link` / `link_weighted` / `unlink` (validation par `C` à chaque lien)
- `remove_node` (supprime le nœud + ses liens incidents ; ids stables, aucune
  re-validation nécessaire) et `compact_ids` (renumérotation dense `0..n`,
  renvoie l'ancienne carte old -> new)
- `duplicate_subtree`, `induced_subtree`, `filter`, `diff_subtrees`, `meld`
  (confluent, Demaine et al. — `UniquePath` seulement)

## Validation et structure

- `check_invariants` (`UniquePath`), `has_back_edge`, `has_diamond`,
  `topological_order`, `transitive_reduction`
- `canonical_hash` (WL itéré), `canonical_hash_fast` (1 passe AHU, ~465× plus
  rapide à n=1000), `dfs_sequence_hash` — invariants sous renumérotation des ids
  et réordonnancement des enfants

## Chemins pondérés et dominateurs

- `dijkstra`, `astar` (`shortest_path`, Dijkstra 1959 ; Hart-Nilsson-Raphael
  1968) — coûts sur les arêtes via `link_weighted`
- `dag_longest_path` / `dag_longest_path_length` : plus long chemin du DAG en
  O(V+E) par relaxation sur l'ordre topologique, coûts négatifs admis
  (Cormen ch. 24.5 ; networkx `dag_longest_path` ; JGraphT `DAGShortestPath`)
- `dag_longest_path_weighted` : variante qui lit directement les poids stockés
  (`E: Into<f64>`), sans closure de coût
- `immediate_dominators`, `dominator_chain`, `dominates` (Cooper-Harvey-Kennedy
  2001, itératif sur le reverse post-ordre)

## Génération aléatoire

- `random_multitree` (Frieze & Pegden, arXiv:2110.08876), `random_dag`

## Écosystème petgraph (feature `petgraph-compat`)

`&Graph` implémente les traits `visit` de petgraph (`GraphBase`, `Data`,
`GraphProp`, `Visitable`, `NodeIndexable`, `IntoNeighbors`,
`IntoNeighborsDirected`, `IntoNodeIdentifiers`, `IntoNodeReferences`,
`IntoEdgeReferences`) : tous les algorithmes de petgraph (SCC, toposort,
connectivité, flot max, export DOT, …) tournent directement sur un multitree
contraint.

## Domaine (payload `Node` par défaut)

- `status` / `backprop` (propagation de complétion), `sort_children`
- module `date` : parsing/formatage `YYYY-MM-DD`, bornes de journée
  (convention grit : le jour commence à 4 h du matin)

## Performances connues (session 2026-12-18, v0.3.0/0.4.0)

Voir le [wiki — Benchmarks](https://github.com/Ciriol/mirt/wiki/Benchmarks) :
`validate_new_link` clone le graphe par lien (~1 ms à n=600),
`transitive_reduction` ~2,9 s et `random_multitree` ~11,7 s à n=1000 — points
chauds suivis dans la [feuille de route](roadmap.md).
