# petgraph-compat — the petgraph algorithm ecosystem on `&Graph`

🇫🇷 [Version française](petgraph-compat.fr.md)

The optional feature `petgraph-compat` (dependency: `petgraph` 0.8) implements
petgraph's `visit` traits for mirt graphs, so a selection of petgraph
algorithms runs **directly on `&Graph<C, N, E, Ix>`** — while the `Constraints`
type parameter still guarantees the structural invariants (no cycles, no
diamonds) at construction time.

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

## Traits implemented

On `Graph` (owned): `GraphBase`, `Data`, `GraphProp` (directed), `Visitable`,
`NodeIndexable` (`node_bound()` = max id + 1, so stable ids and the holes left
by `remove_node` are respected), `NodeCount`.

On `&Graph`: `IntoNeighbors`, `IntoNeighborsDirected`, `IntoNodeIdentifiers`,
`IntoNodeReferences`, `IntoEdgeReferences`, `IntoEdges`, `IntoEdgesDirected`
(edge traits require `E: Copy`).

Node ids are mirt's `Ix` (default `i64`), **not** petgraph's `NodeIndex`.

## Verified working on any mirt graph (petgraph 0.8.3)

Verified on 2026-12-22 by compiling **and running** each algorithm on
`Graph<Dag>` with **holed, 1-based ids** (the mirt convention — stable ids,
holes allowed), with correctness assertions. Executable counterpart:
`tests/petgraph_compat.rs`.

**Scope of « verified » (tightened 2026-12-26): directed algorithms only.**
`&Graph` exposes **outgoing** neighbors via `IntoNeighbors`; algorithms with
*undirected* semantics therefore do not see a true undirected projection and
their results can depend on iteration order. They are listed separately below
and are **not** covered by the « verified » claim until the dedicated
undirected view lands.

| Algorithm | Notes |
|---|---|
| `toposort` | parent-before-child order |
| `is_cyclic_directed` | always `false` on a valid mirt graph (acyclic by construction) |
| `has_path_connecting` | reachability, directed |
| `tarjan_scc`, `kosaraju_scc` | trivially one SCC per node on acyclic graphs |
| `dominators::simple_fast` | mirt also has its own `dominators` module |
| `all_simple_paths` | needs `NodeCount` (added 2026-12-22) |
| `dijkstra`, `bidirectional_dijkstra`, `astar` | hash-map based, safe with holes |
| `bellman_ford`, `find_negative_cycle` | `node_bound`-indexed, safe with holes; `bellman_ford` requires `E: FloatMeasure` (e.g. `f64` weights) |
| `spfa` | `node_bound`-indexed, safe with holes |
| `johnson` | **all-pairs shortest paths**, `node_bound`-indexed, safe with holes |
| `petgraph::dot::Dot` | DOT export (see also mirt's own `to_dot()`) |

### Undirected semantics — not verified on `&Graph` (pending undirected view)

These algorithms compile and run on `&Graph`, but they treat the input **as
if undirected** while `IntoNeighbors` only yields **outgoing** neighbors. The
result is therefore not a true undirected computation and could historically
depend on `HashMap` iteration order (a `greedy_matching` flake was reproduced
on v0.17.0). They are smoke-tested in `tests/petgraph_compat.rs` but **removed
from the « verified » table** until a dedicated fail-closed undirected view
(planned) provides correct semantics with differential tests against a
`petgraph::Graph<_, _, Undirected>` reference:

| Algorithm | Status |
|---|---|
| `is_cyclic_undirected`, `is_bipartite_undirected` | undirected semantics — not verified on `&Graph` |
| `bridges` | undirected semantics; requires `E: Copy` — not verified |
| `greedy_matching`, `maximum_matching` | undirected semantics — not verified |
| `dsatur_coloring` | undirected semantics — not verified |
| `min_spanning_tree`, `min_spanning_tree_prim` | undirected semantics — not verified |
| `articulation_points` | undirected semantics **and** compact-ids requirement — not verified |

## Iterator order contract (determinism, since 2026-12-26)

All iterators exposed on `&Graph` yield items in a **canonical sorted order**,
independent of insertion order and of the per-process `HashMap` seed:

- `node_identifiers()`, `node_references()`: ascending node id;
- `edge_references()`: lexicographic `(source, target)`;
- `neighbors(a)`, `neighbors_directed(a, Outgoing)`: ascending child id;
  `neighbors_directed(a, Incoming)`: ascending parent id;
- `edges(a)`, `edges_directed(a, Outgoing)`: ascending target;
  `edges_directed(a, Incoming)`: ascending source.

This makes directed algorithms that enumerate nodes/neighbors deterministic
across processes. The contract covers **mirt's iterators only** — petgraph's
own internal `HashMap`s are not sorted. Petgraph's `UndirectedAdaptor` chains
`Incoming` then `Outgoing` neighbors/edges, each half following the order
above. Executable counterpart: `iterator_order_contract_canonical` in
`tests/petgraph_compat.rs`.

## Requires compact ids (0..n) — sharp edge

These algorithms allocate by `node_count()` and index by `to_index()`: they
are only correct when ids are exactly `0..n` (e.g. after
[`compact_ids()`](../src/model.rs)), and **may panic otherwise** (index out of
bounds). This is the same sharp edge petgraph has with its own `StableGraph`.
Verified working on a compact graph (`tests/petgraph_compat.rs`):

| Algorithm | Notes |
|---|---|
| `page_rank` | ranks vector indexed by `to_index` |
| `k_shortest_path` | counter vector indexed by `to_index` |
| `articulation_points` | **also undirected semantics** — see the caveat above; compact ids required, not verified |

## Not available on `&Graph` (deliberate or out of scope)

| Reason | Algorithms | Decision |
|---|---|---|
| `NodeCompactIndexable` marker | `connected_components`, `floyd_warshall` | **Deliberately not implemented**: mirt ids are stable with holes, and petgraph itself excludes its hole-y `StableGraph` from this marker — implementing it would make `floyd_warshall` panic on non-compact graphs. Use `johnson` for all-pairs shortest paths. |
| `NodeId: GraphIndex` | `is_isomorphic` (VF2 family), `greedy_feedback_arc_set` | Blocked by design: petgraph's `GraphIndex` only exists for its own `NodeIndex`/`EdgeIndex`. |
| `GetAdjacencyMatrix` | `maximal_cliques` | Out of scope unless a real need emerges. |
| `EdgeCount` / `EdgeIndexable` / `DataMap` | `ford_fulkerson`, `dinics` (max flow) | Edge-index machinery mirt does not have; out of scope unless a real need emerges. |
| petgraph feature gates | `parallel_johnson`, `parallel_page_rank` (`rayon`), `steiner_tree` (`stable_graph`) | petgraph features mirt does not enable (no dependency without justification, per AGENTS.md). |
| by-value API | `condensation` | Takes a petgraph `Graph` **by value** (not visit-trait based) — build a petgraph copy if needed. |

For weighted shortest paths on mirt graphs, mirt's own `shortest_path`
module (`dijkstra`, `astar`, `dag_longest_path*`) also works directly on
`Graph` without the compat feature — the petgraph-compat variants and the
native ones overlap by design; pick either.

## Caveats

- **Directed semantics**: mirt graphs are directed and `IntoNeighbors` yields
  **outgoing** neighbors only. Algorithms with undirected semantics
  (`bridges`, `greedy_matching`, `maximum_matching`, `is_bipartite_undirected`,
  `is_cyclic_undirected`, `dsatur_coloring`, `min_spanning_tree`,
  `articulation_points`) do **not** operate on a true undirected projection
  on `&Graph` — see the dedicated section above; a fail-closed undirected
  view is planned.
- **Acyclic by construction**: SCC/cycle-detection algorithms always return
  the trivial answer on a valid mirt graph — they are mainly useful on
  imported data before validation (see the import router, issue #7).
- `E: Copy` is required for algorithms consuming edge references
  (`bridges`, `Dot` with edge labels…).

## Owned conversions and projections (Unreleased)

The `conversion` module complements the visit-trait surface for owned
`petgraph::Graph` values:

- `from_petgraph` and `to_petgraph` convert in both directions with a
  bidirectional `IdMap`; payload ids define mirt ids and weights are cloned.
- `project_petgraph` builds an induced subgraph and returns crossing edges in
  `BoundaryEdge` values, preserving their original endpoints and weights.
- Construction is fail-closed. Internal parallel edges, constraint violations
  and adjacency links without weights are rejected rather than silently lost.
- `petgraph::StableGraph` is not covered yet. Mappings and projections are
  snapshots and must be rebuilt after id-changing operations or source edits.

`classify_raw_structure(nodes, links)` is also public for tolerant raw-input
classification; it is distinct from the fail-closed conversion/build path.
See [`src/conversion.rs`](../src/conversion.rs) and
[`tests/conversion.rs`](../tests/conversion.rs).

## See also

- [`src/petgraph_compat.rs`](../src/petgraph_compat.rs) — the implementation
  and its unit tests
- [Library comparison — remaining gaps](roadmap.md#library-comparison--remaining-gaps-audit-2026-12-21)
  — where this surface fits in the roadmap
