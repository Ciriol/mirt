# petgraph-compat — petgraph on `&Graph` and validated undirected views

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

Verified by compiling **and running** each algorithm on
`Graph<Dag>` with **holed, 1-based ids** (the mirt convention — stable ids,
holes allowed), with correctness assertions — first verified 2026-12-22,
surface last re-verified 2026-12-26 against petgraph 0.8.3 (cf. the module
doc of `src/petgraph_compat.rs`) and continuously pinned since by the
executable counterpart `tests/petgraph_compat.rs` in CI.

**Scope of « verified » on `&Graph`: directed algorithms only.** `&Graph`
exposes **outgoing** neighbors via `IntoNeighbors`; algorithms with
*undirected* semantics do not see a true undirected projection there. Their
verified surface is the separate fail-closed `try_undirected()` view below,
not direct calls on `&Graph`.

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

### Undirected algorithms — verified through `try_undirected()`

Calling these algorithms directly on `&Graph` is **not** a verified undirected
computation: `IntoNeighbors` yields outgoing neighbors only. Use
`Graph::try_undirected()` instead. It returns petgraph's `Copy`
`UndirectedAdaptor<&Graph>` after fail-closed validation:

```rust
use mirt_core::{Dag, Graph, Node};
use petgraph::algo::{bridges::bridges, maximum_matching};

let mut g: Graph<Dag, Node, ()> = Graph::new();
for id in 0..3 {
    g.add_node(Node::new(id, format!("n{id}")));
}
g.link(0, 1).unwrap();
g.link(1, 2).unwrap();

let view = g.try_undirected().expect("compact, coherent, simple graph");
assert_eq!(maximum_matching(view).len(), 1);
assert_eq!(bridges(view).count(), 2);
```

Validation rejects, with a structured `UndirectedError`:

- ids other than exactly `0..n` (use `compact_ids()` on a copy first, or
  [`Graph::try_undirected_compacted()`](#holed-ids--try_undirected_compacted)
  below);
- node-id mismatches, dangling or asymmetric adjacency, orphan or missing
  weights;
- self-loops, duplicate links and reciprocal directed pairs, which would
  collapse onto the same undirected edge.

Direction is ignored only after these checks. A directed cycle of length
greater than two is accepted when the normalized undirected graph is simple;
a reciprocal pair is rejected. Validation takes expected **O(V log V +
E log E)** time and O(V + E) temporary memory, never O(max_id) memory. See
[the measured validation cost](benchmarks.md).

| Algorithm | Bounds and petgraph limits | Differential oracle in `tests/undirected.rs` |
|---|---|---|
| `is_cyclic_undirected` | `E: Copy` | Boolean identical to the `Undirected` reference |
| `is_bipartite_undirected` | any `E`; **only the start node's component** | Compared from every node, covering every component |
| `bridges` | `E: Copy`; simple graph required | Exact canonical endpoint sets |
| `greedy_matching` | any `E`; heuristic, no maximum cardinality guarantee | Valid symmetric matching and deterministic repeated output |
| `maximum_matching` | `E: Copy` | Reference cardinality, independent brute force, matching validity |
| `dsatur_coloring` | `E: Copy`; heuristic, not generally minimal | Proper coloring and deterministic repeated output |
| `min_spanning_tree` (Kruskal) | `N: Clone`, `E: Copy + Clone + PartialOrd` | Same total weight and valid minimum spanning forest; exact edges with unique weights |
| `min_spanning_tree_prim` | same bounds; **one component only** | Iterator fully consumed; same total weight on connected graphs |
| `articulation_points` | `N: Clone`, `E: Copy + Clone + PartialOrd` | Exact node-id sets after index mapping |

`page_rank` and `k_shortest_path` are **not** part of this verified view
surface: their documented usage remains direct `&Graph` with directed
semantics. Merely compiling on the adaptor does not establish algorithm
semantics.

The suite exhaustively checks all 64 simple four-node graphs with both
distinct and equal weights (128 cases), 24 deterministic seeded five/six-node
graphs, and named boundary shapes (empty, singleton, isolates, chains, stars,
triangles, disjoint graphs, complete and bipartite graphs, odd cycles). It
also checks iterator order/size hints, structured refusal of invalid inputs,
and generic ids/non-`Copy` weights where petgraph permits them.

### Holed ids — `try_undirected_compacted()`

`Graph::try_undirected()` refuses stable ids with holes (e.g. after
`Graph::remove_node`). `Graph::try_undirected_compacted()` is the convenience
counterpart: it clones the graph, renumbers the copy densely to `0..n` (strict
`try_compact_ids()` — incoherent input is refused, never silently dropped),
runs the same fail-closed validation, and returns a `CompactedUndirected`
owning the copy plus the id maps. The original graph is left unchanged.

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
g.remove_node(1).unwrap(); // hole: ids {0, 2, 3}

assert!(g.try_undirected().is_err()); // holed ids refused
let compacted = g.try_undirected_compacted().expect("valid copy");
let view = compacted.view(); // UndirectedAdaptor over the compacted copy
assert_eq!(bridges(view).count(), 1);
// Map algorithm results back to the original ids:
assert_eq!(compacted.to_original(1), Some(2));
```

- `view()` is infallible: validation ran at construction and the inner copy
  is never exposed mutably. The adaptor is `Copy` — bind it once and reuse it.
- `to_original(compact)` / `to_compact(original)` map results both ways;
  `id_map()` exposes the original → compact map (same contract as
  `compact_ids()`); `compacted_graph()` gives read-only access to the copy.
- Error witnesses stay in the **original** id space: the structure is
  validated before any renumbering.
- Cost: structure validation + one full clone + renumbering + a second full
  validation of the copy — expected O(V log V + E log E), O(V + E) temporary
  memory; requires `N: Clone` and `E: Clone`.
- Differential-tested in `tests/undirected.rs`: holed fixture against a native
  `Undirected` reference (bridges, articulation points, matchings, DSATUR,
  Kruskal, cycle/bipartiteness), refusal witnesses in original ids, generic
  ids, `Clone` non-`Copy` weights, compact and empty inputs.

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

## Node ids must be representable as `usize` indices (F5, 2026-12-28)

A negative signed id **wraps** when widened (`-5i64 as usize` is huge) and an
id too large for the platform **truncates**: node-indexed algorithms
(`tarjan_scc`, `is_cyclic_undirected`, `bellman_ford`, `spfa`, `johnson`,
`min_spanning_tree`, matchings, …) allocate by `node_bound()` and index by
`to_index()`, and used to panic deep inside petgraph with an opaque
allocation/bounds error — reachable via the public API
(`add_node(Node::new(-5, …))` then `tarjan_scc(&g)`).

Since the F5 fix (backlog note 119, design « validator + fail-fast »):

- the `NodeIndexable` impl **fails fast with a readable message** on
  unrepresentable ids — the trait has no error channel, so this is a
  documented contract violation, not a recoverable error;
- `Graph::check_petgraph_node_ids()` (+ `PetgraphNodeIdError`) validates a
  whole graph beforehand, with a deterministic witness (first offending id in
  ascending order), so the violation can be *handled* instead of panicking;
- `IndexType::is_representable_as_index()` is the underlying round-trip
  predicate (`from_usize(to_usize(self)) == self`);
- `node_bound()` also panics readably when `max_id + 1` overflows `usize`.

Only **representability** is checked here — ids with holes are fine (see the
compact-ids section below for the stricter requirement of some algorithms).
Algorithms that never call `node_bound`/`to_index` (`kosaraju_scc`,
`toposort`, `dijkstra`, `has_path_connecting`, …) key their maps by node id
and keep working on any ids. Phase-0 probes: `tests/p0_petgraph_node_ids.rs`.

## Requires compact ids (0..n) — sharp edge on direct `&Graph`

`page_rank`, `k_shortest_path` and a direct `articulation_points(&graph)` call
allocate by `node_count()` and index by `to_index()`: they require ids exactly
`0..n` (e.g. after [`compact_ids()`](../src/model.rs)) and **may panic on
holes** (index out of bounds). This is the same sharp edge petgraph has with
its own `StableGraph`.

| Direct `&Graph` algorithm | Status |
|---|---|
| `page_rank` | Directed; verified on a compact graph |
| `k_shortest_path` | Directed; verified on a compact graph |
| `articulation_points` | Compiles but is **not a valid undirected computation** on `&Graph`; may panic on holes — use the view below |

Node-indexed algorithms on the undirected view, including
`articulation_points`, are protected by `try_undirected()`: non-compact ids
and non-simple graphs are refused before any algorithm runs.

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
  **outgoing** neighbors only. Algorithms with undirected semantics must use
  `Graph::try_undirected()`; direct calls on `&Graph` are not a verified
  undirected projection. Directed algorithms that merely compile on the
  undirected adaptor are not thereby semantically valid either.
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
  Payload ids not representable as petgraph node indices (negative or too
  large for `usize`) are rejected by `from_petgraph`/`project_petgraph`
  (`ConversionError::PetgraphNodeId`, only kept nodes are checked in
  projections); `to_petgraph` is unaffected (dense output indices, mirt ids
  only in payloads/`IdMap`).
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
