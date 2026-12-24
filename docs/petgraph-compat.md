# petgraph-compat — the petgraph algorithm ecosystem on `&Graph`

🇫🇷 [Version française](petgraph-compat.fr.md)

The optional feature `petgraph-compat` (dependency: `petgraph` 0.8) implements
petgraph's `visit` traits for mirt graphs, so a selection of petgraph
algorithms runs **directly on `&Graph<C, N, E, Ix>`** — while the `Constraints`
type parameter still guarantees the structural invariants (no cycles, no
diamonds) at construction time.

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

## Traits implemented

On `Graph` (owned): `GraphBase`, `Data`, `GraphProp` (directed), `Visitable`,
`NodeIndexable` (`node_bound()` = max id + 1, so stable ids and the holes left
by `remove_node` are respected).

On `&Graph`: `IntoNeighbors`, `IntoNeighborsDirected`, `IntoNodeIdentifiers`,
`IntoNodeReferences`, `IntoEdgeReferences` (requires `E: Copy`).

Node ids are mirt's `Ix` (default `i64`), **not** petgraph's `NodeIndex`.

## Verified working algorithms (petgraph 0.8.3)

Verified on 2026-12-22 by compiling **and running** each algorithm on a
`Graph<Dag>` (compile + runtime check, not just trait inspection):

| Algorithm | Notes |
|---|---|
| `toposort` | parent-before-child order |
| `is_cyclic_directed` / `is_cyclic_undirected` | always `false` directed (acyclic by construction); the *undirected projection* may contain cycles |
| `has_path_connecting` | reachability |
| `tarjan_scc`, `kosaraju_scc`, `scc` | trivially one SCC per node on acyclic graphs |
| `is_bipartite_undirected` | undirected semantics |
| `dominators::simple_fast` | mirt also has its own `dominators` module |
| `bridges` | undirected semantics; requires `E: Copy` |
| `greedy_matching` | undirected semantics |
| `petgraph::dot::Dot` | DOT export (see also mirt's own `to_dot()`) |

## Not available on `&Graph` today

Checked against petgraph 0.8.3 sources and by compile tests — these algorithms
require visitor traits mirt does not implement yet:

| Missing trait | Algorithms blocked | Effort to unblock |
|---|---|---|
| `IntoEdges` / `IntoEdgesDirected` | `dijkstra`, `bidirectional_dijkstra`, `astar`, `bellman_ford`, `find_negative_cycle`, `spfa`, `floyd_warshall`, `johnson`, `k_shortest_path`, `ford_fulkerson`, `dinics`, `min_spanning_tree` (+ `_prim`), `maximum_matching`, `dsatur_coloring`, `articulation_points`, `page_rank` | moderate: edge-iterator types to write |
| `NodeCount` | `all_simple_paths`, `page_rank`, `bellman_ford`, `k_shortest_path`… | trivial (`all_ids().len()`) |
| `NodeCompactIndexable` | `floyd_warshall`, `connected_components`… | trivial (`is_compact()` + existing `NodeIndexable`) |
| `GetAdjacencyMatrix` | `maximal_cliques` | moderate |
| `NodeId: GraphIndex` | `is_isomorphic` (VF2 family), `greedy_feedback_arc_set` | blocked by design: petgraph's `GraphIndex` is only implemented for its own `NodeIndex`/`EdgeIndex` |

Also gated behind petgraph features mirt does not enable: `parallel_johnson`
and `parallel_page_rank` (petgraph `rayon` feature), `steiner_tree`
(`stable_graph` feature). `condensation` takes a petgraph `Graph` **by value**
(not visit-trait based) — build a petgraph copy if needed.

For weighted shortest paths on mirt graphs, use mirt's own `shortest_path`
module (`dijkstra`, `astar`, `dag_longest_path*`), which works directly on
`Graph` without the compat feature.

## Caveats

- **Directed semantics**: mirt graphs are directed; algorithms with undirected
  semantics (`bridges`, `greedy_matching`, `is_bipartite_undirected`,
  `is_cyclic_undirected`) operate on the undirected projection.
- **Acyclic by construction**: SCC/cycle-detection algorithms always return
  the trivial answer on a valid mirt graph — they are mainly useful on
  imported data before validation (see the import router, issue #7).
- `E: Copy` is required for algorithms consuming edge references
  (`bridges`, `Dot` with edge labels…).

## See also

- [`src/petgraph_compat.rs`](../src/petgraph_compat.rs) — the implementation
  and its unit tests
- [Library comparison — remaining gaps](roadmap.md#library-comparison--remaining-gaps-audit-2026-12-21)
  — where this surface fits in the roadmap
