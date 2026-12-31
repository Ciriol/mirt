# Architecture and constraints 🇬🇧

> 🇬🇧 **English** · 🇫🇷 [Version française](../architecture.md) · back to the [index](README.md)
> Up to date v0.18.0 (2026-12-31).

## `Graph<C: Constraints = Multitree, N = Node, E = (), Ix: IndexType = i64>` (v0.6.0)

Four genericity axes:

- **node id type** `Ix: IndexType` (v0.6.0, default `i64`) — implemented for
  `u16, u32, u64, usize, i16, i32, i64` (`src/index.rs`). Small unsigned types
  are ~12 % faster on hash-heavy workloads (cache):
  `Graph<Multitree, Node<u32>, (), u32>`. Monomorphization makes the type
  cost zero on CPU (verified by hyperfine benchmark).

- **constraints** `C` (`src/constraints.rs`) — see below;
- **node payload** `N: NodeData` — since chantier A2 (Unreleased), the trait is
  reduced to identity and labelling: `id`/`set_id` (required) and the
  `is_date_node`/`label_hash` hooks (with defaults). Adjacency no longer lives
  in the payload: it is stored in `Graph::adj` (private field) and read through
  `Graph::children(id)`/`Graph::parents(id)`; `link`/`unlink` remain the only
  mutation paths, so constraint validation remains in charge of every
  structural change. `PayloadNode<T>` provides a ready-made generic wrapper
  (payload without adjacency);
- **edge weight** `E` (default `()`): stored in `Graph.weights`, set via
  `link_weighted`, read via `edge_weight`, removed by `unlink`, preserved by
  `filter`/`induced_subtree`/`transitive_reduction`.

## Constraint sets

- **`Multitree`** (default): no self-loop, no cycle, no diamond —
  purely structural. Implements the `UniquePath` marker. Trees and forests
  are special cases: a tree is a connected multitree with a single root and
  at most one parent per node; a forest is a multitree whose components are
  trees (several roots allowed — connectivity is not required, the
  invariants are per component).
- **`Dag`**: acyclicity only, diamonds allowed (criss-cross history).
- **`DateRooted<C>`** (v0.5.0, opt-in): on top of `C`, adds the grit-rs rule
  "a date node (`NodeData::is_date_node` → `true`) cannot receive a parent" —
  for the default `Node`, a strict `YYYY-MM-DD` name.
  `Graph<DateRooted<Multitree>>` = ≤ 0.4.0 behaviour.

`validate_new_link`/`link` delegate the checks to `C::check_link`, which
receives the graph **without** the tentative edge (contract since v0.7.0,
commit `9587b3b` — no more graph clone per link) and answers "would adding it
violate the constraint?" (local reachability checks):

```rust
fn check_link<G: Constraints, N: NodeData<Ix>, E, Ix: IndexType>(
    g: &Graph<G, N, E, Ix>,
    origin: Ix,
    dest: Ix,
) -> Result<(), LinkError<Ix>>;
```

The graph is generic over `G` so that combinators (e.g. `DateRooted`) can
delegate to the wrapped set. Zero cost: static monomorphization.

## `UniquePath` bounds

`lowest_common_ancestor` (singular), `meld` and `check_invariants` require
`where C: UniquePath`: path uniqueness between *comparable* nodes (no
diamond, Kirsh CHI'94) is what makes the meld well defined (Demaine et al.).
`paths_between`, `transitive_reduction`, `duplicate_subtree` remain available
for any `C`.

**LCA precision**: unique paths between *comparable* nodes only make the LCA
unique when the common ancestors are comparable — the single-root-per-
component case. With several roots (a forest is a valid multitree), two
nodes may have several incomparable LCAs: in `1→3, 1→4, 2→3, 2→4`, both 1 and
2 are LCAs of 3 and 4. The singular then returns the smallest-id LCA
(deterministic).

## LCA in a general DAG

`lowest_common_ancestors(a, b) -> Vec<NodeId>` (plural) exists for any `C`:
minimal common ancestors. In a strict single-root multitree, this is the
singular LCA; with several roots or in a general DAG, several incomparable
LCAs are possible — the strict/general dichotomy is formalised by
arXiv:2511.07965.

## Encapsulation (since 0.3.0)

`Graph.nodes` is **private**: invariants can no longer be violated by direct
mutation of the map. Read via `nodes()`; write only via `link`/`unlink`/`add_node`
(validated).

## Deferred construction, global validation and transactions (v0.15.0)

Three modules from the "Radiate" integration plan (PR #20–#23):

- **global validation** — `Graph::validate_global()` (`src/model.rs`) +
  `GlobalConstraints` (`src/constraints.rs`) + `ValidationError`
  (`src/validation.rs`):
  `Graph::validate_global()` checks the whole structure (key/payload
  coherence, symmetric adjacency, weights in **both directions** — orphan
  weights *and* links without a weight entry, `MissingWeight` — acyclicity)
  then delegates to `C::check_global` — `Multitree` detects diamonds there
  (`find_diamond`), `Dag` only checks acyclicity. `ValidationError` errors
  carry **structured witnesses** (offending nodes/edges, deterministic order).
- **`src/builder.rs` — `GraphBuilder<C, N, E, Ix>`**: declarative construction
  through a journal of typed operations (`BuildOp`). Links may reference nodes
  declared later (nodes are applied first, then links, in journal order).
  `build()` materialises the graph through internal raw primitives —
  **without incremental per-link validation** while accumulating — then
  guarantees validity via `validate_global` before returning anything:
  **fail-closed**, an invalid graph is never exposed. `BuildError` carries the
  index of the offending operation and the associated `ValidationError`.
  `build_with_closure` additionally rebuilds the incremental closure via
  `try_rebuild_closure` (**fail-closed**: graph validation first, closure
  marked fresh only after complete success — P0 MR 2; opt-in, O(V·(V+E)) —
  see [benchmarks](../benchmarks.md)).
- **Closure invalidation policy (P0 MR 2)**: `add_node`, `get_mut`,
  `unlink`, `remove_node` and `compact_ids` mark the closure **stale**
  without rebuilding it; queries then fall back to on-the-fly BFS
  reachability. A fresh closure can therefore never remain authoritative
  on a desynchronised graph (P0 review defect: cycle accepted after a
  `get_mut` bypass). Chantier A3-3 (vault note 126, arbitrage #3, hardened
  2026-12-31): in its current form, `update_payload(id, deep_clone, f)`
  applies `f` to a **candidate produced by `deep_clone`**. This callback must
  return an independent copy: a shallow `Clone` (`Rc<RefCell<_>>`,
  `Arc<Mutex<_>>`, etc.) does not guarantee atomicity. The method checks
  identity and global constraints, then commits atomically without
  invalidating the closure. Every rejection returns `PayloadUpdateError` and
  strictly restores nodes, adjacency, weights and closure when the callback
  honors this contract. Built-in
  constraints use the fresh-closure validity certificate; stale closures and
  external constraints use full `validate_global`. `get_mut` remains
  deprecated (low-level access kept, P1 debt).
- **`src/transaction.rs` — `Graph::transaction()`**: atomic transaction by
  **clone-on-write**. The operations (`add_node`, `link`, `link_weighted`,
  `unlink`, `remove_node`) are validated one by one on the working copy;
  `commit()` is infallible, `commit_with(validator)` only applies the copy if
  the validator accepts it (e.g. `validate_global` — whole-graph guarantee on
  top of the per-operation checks), otherwise the original remains strictly
  unchanged. Drop without commit = rollback (nodes, weights, adjacency and
  incremental closure preserved). `try_compact_ids()` (strict variant of
  `compact_ids`) refuses incoherent graphs (`ValidationError` on the first
  inconsistency found) instead of silently renumbering.

## Graph analysis modules and imports (v0.16.0–v0.17.0)

From the jgrapht-rs integration plan (milestones #37–#42, consumed in v0.17.0)
and the IP network demo (v0.16.0) — detailed catalogue in
[algorithmes.md](../algorithmes.md) (French), references in
[references.md](../references.md):

- **`src/centrality.rs`** (v0.16.0 betweenness; v0.17.0 closeness /
  harmonic / degrees): Brandes O(V·E) unweighted betweenness, closeness with
  improved Wasserman–Faust scaling, harmonic (sum of inverse distances, robust
  to disconnected graphs), degrees normalised by n−1 — **incoming** semantics
  for directed graphs (networkx default). Eigenvector centrality
  **deliberately absent**: the adjacency matrix of a DAG is nilpotent (zero
  eigenvalues).
- **`src/community.rs`** (v0.16.0 modularity; v0.17.0 detectors):
  `modularity` (Newman & Girvan 2004) evaluates a provided partition;
  `label_propagation_communities` (Raghavan et al. 2007) and
  `louvain_communities` (Blondel et al. 2008) detect communities — everything
  is computed on the **undirected projection** (simple graph in a DAG),
  deterministic for a given seed.
- **`src/structure.rs`** (v0.17.0): **k-core** decomposition
  (Batagelj & Zaveršnik 2003), **clustering** coefficients and transitivity
  (Watts & Strogatz 1998), `count_paths`, `all_topological_sorts`,
  `is_antichain`, `contract_nodes`, `union`, `intersection`/`difference` —
  undirected measures (networkx/igraph conventions).
- **Dilworth pair** (v0.17.0, `src/model.rs`): `max_antichain` /
  `min_chain_cover` on the poset induced by reachability.
- **`src/io.rs`** (v0.17.0): **node-link JSON** and **GraphML** readers
  (features `node-link-json`/`graphml`), `AutoImport` (Multitree/Dag dispatch
  via `classify_constraints`) and `RoutedImport` (cyclic data routed to a
  `petgraph::Graph`, feature `petgraph-compat`) — issue #7 closed.
- **`src/conversion.rs`**: owned conversions `from_petgraph` / `to_petgraph` /
  `project_petgraph` with bidirectional `IdMap`, fail-closed, weights
  preserved.
- **CIDR demo** (v0.16.0): `examples/cidr_lpm.rs` — longest-prefix match on
  IP prefixes (RFC1918 aggregates), `FromStr`/`subnets()`/`summarize()`
  helpers.

## petgraph interoperability (feature `petgraph-compat`)

petgraph `visit` traits on `&Graph` — **verified** surface (compilation
+ execution against petgraph 0.8.3, see
[petgraph-compat](../petgraph-compat.md)):

- **directed** algos: toposort, SCC, reachability, dominators, weighted
  shortest paths (dijkstra, astar, bellman_ford, spfa, johnson all-pairs —
  visitor traits completed in v0.17.0, PR #43/#44), DOT export;
- **undirected** algos: via the fail-closed `try_undirected()` view
  (Unreleased, MR 3) + `try_undirected_compacted()` helper for ids with holes
  (MR 4);
- out of surface: `NodeCompactIndexable` (connected_components,
  floyd_warshall), VF2, maximal cliques, max flow;
  `page_rank`/`k_shortest_path` directed on compact graphs only.

## petgraph-compat hardening (MR 1–4, Unreleased 2026-12-26)

Four MRs merged on master on 2026-12-26 (details and PR links in
[roadmap](../roadmap.md), measurements in
[benchmarks](../benchmarks.md)):

- **MR 1** (PR #62): `petgraph-compat` iterators in **sorted canonical
  order** (cross-process determinism, `greedy_matching` flake fix,
  100/100 repetitions) — measured cost +~9-10 % on that single path, native
  path unchanged.
- **MR 2** (PR #63): CI job `test / checked features` + anti-zero-test guard +
  required check at the ruleset — the cfg-gated suites finally run in CI (no
  runtime impact).
- **MR 3** (PR #64): `Graph::try_undirected()` + `UndirectedError` —
  **fail-closed** undirected view (ids `0..n`, simple graph, coherent
  weights/adjacency) before any algorithm; exhaustive differential tests
  against native petgraph `Undirected` references.
- **MR 4** (PR #65): `Graph::try_undirected_compacted()` +
  `CompactedUndirected` — opt-in helper for stable ids with holes
  (`remove_node`), bidirectional id maps, error witnesses in original ids.
  Phase 4 (zero-copy view) postponed to a pre-v1.0 re-arbitration.
