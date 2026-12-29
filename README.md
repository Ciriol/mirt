<h1 align="center">mirt-core</h1>

<p align="center"><i>MIRT — <b>M</b>ultitree <b>I</b>s a <b>R</b>ecursive <b>T</b>ree</i></p>

<p align="center">🇬🇧 <b>English</b> &nbsp;·&nbsp; 🇫🇷 <a href="README.fr.md">Français</a></p>

<p align="center">
  <a href="https://crates.io/crates/mirt-core"><img src="https://img.shields.io/crates/v/mirt-core.svg" alt="crates.io version"></a>
  <a href="https://docs.rs/mirt-core"><img src="https://docs.rs/mirt-core/badge.svg" alt="docs.rs"></a>
  <a href="https://github.com/Ciriol/mirt/actions/workflows/ci.yml"><img src="https://github.com/Ciriol/mirt/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://mybinder.org/v2/gh/Ciriol/mirt/HEAD?urlpath=lab/tree/binder/demo.ipynb"><img src="https://mybinder.org/badge_logo.svg" alt="Binder"></a>
  <a href="https://codespaces.new/Ciriol/mirt"><img src="https://github.com/codespaces/badge.svg" alt="Open in GitHub Codespaces"></a>
</p>

A Rust library for **multitrees with constraints**: a DAG in which the subgraph
reachable from any vertex induces a tree — equivalently, no cycles, no
"diamonds", and a unique directed path between comparable nodes
(Furnas & Zacks, CHI'94; Kirsh, CHI'94).

This is a **general-purpose library**: the graph is generic over its link
constraints, its node payload and its edge weights, and an optional
`petgraph-compat` feature plugs it into the petgraph algorithm ecosystem.
It was originally extracted from [grit-rs](https://github.com/Ciriol/grit-rs)
(a multitree-based task manager), whose domain model is the default `Node`.

## Features

- In-memory [`Graph`] model, generic over its **link constraints**
  (`Graph<C: Constraints = Multitree>`), its **node payload** (`N: NodeData =
  Node`) and its **edge weight** (`E = ()`): strict multitree by default
  (cycles / diamonds rejected), `Graph<Dag>` for a general acyclic graph,
  `Graph<Multitree, MyPayload, f64>` for general-purpose weighted use
- Query algorithms: `is_ancestor`, `paths_between`, `lowest_common_ancestor`
  (unique path, strict only), `lowest_common_ancestors` (any DAG),
  `common_ancestors`, `depth`/`height`/`subtree_size`
- Weighted paths: shortest (`dijkstra`, `astar`) and **longest in O(V+E)**
  (`dag_longest_path` / `dag_longest_path_length` / `dag_longest_path_weighted`,
  negative costs allowed in a DAG — networkx/JGraphT semantics), plus **dominators**
  (`immediate_dominators`, `dominator_chain`, `dominates`) on any constrained DAG
- **Betweenness centrality** (`betweenness_centrality`,
  `betweenness_centrality_normalized`) — Brandes O(V·E), unweighted directed:
  highlights bottlenecks / hubs (networkx/igraph semantics; petgraph lacks it)
- **Closeness, harmonic and degree centralities** (`closeness_centrality`,
  `harmonic_centrality`, `degree_centrality` + `in_`/`out_degree_centrality`)
  — incoming semantics (networkx directed default), Wasserman–Faust improved
  scaling for closeness, harmonic robust to disconnected graphs
- **Structural measures on the undirected projection** (`core_number`,
  `degeneracy`, `clustering_coefficient`, `transitivity`, module `structure`)
  — k-core decomposition (Batagelj–Zaversnik) and clustering coefficients
  (Watts–Strogatz), networkx semantics
- **Enumeration & transformations** (`count_paths`, `all_topological_sorts`
  with mandatory limit guard, `is_antichain`, **`max_antichain` /
  `min_chain_cover`** (Dilworth's theorem via maximum bipartite matching),
  `contract_nodes` atomic + constraint-checked, **set operations**:
  `union` (disjoint), **`intersection`**, **`difference`** — path counting
  DP, topological-order enumeration, poset queries and graph surgery
- **Node-link JSON reader** (`from_node_link_json`, module `io`, feature
  `node-link-json`) — fail-closed import (duplicate ids, cycles, diamonds
  and unknown endpoints rejected), networkx-compatible, payload
  construction delegated to a closure
- **GraphML reader** (`from_graphml`, module `io`, feature `graphml`) —
  fail-closed import symmetric of `to_graphml`, tolerant of real-world
  dialects (string ids, namespaces, edges before nodes); directed graphs
  only; the `quick-xml` parser is an optional dependency, enabled only by
  this feature
- **Constraint classification & auto-dispatch** (`Graph::classify_constraints`,
  `auto_from_node_link_json` / `auto_from_graphml`, issue #7) — detect whether
  an imported structure is a strict multitree, a DAG with diamonds, or
  cyclic (with witnesses), and build under the loosest constraints that
  accept it
- **Fully routed imports** (`routed_from_node_link_json` /
  `routed_from_graphml`, feature `petgraph-compat`, issue #7 complete) —
  same as above, but cyclic data is routed to a `petgraph::Graph` instead
  of a bare witness
- **Raw structure classification** (`classify_raw_structure`) — public
  deterministic classification of raw node/link lists, with witnesses;
  undeclared endpoints are added and duplicates deduplicated. Use
  `GraphBuilder` when fail-closed construction is required
- **Mapped petgraph conversions & projections** (`from_petgraph`,
  `to_petgraph`, `project_petgraph`, `IdMap`, feature `petgraph-compat`) —
  fail-closed owned `petgraph::Graph` conversions in both directions and
  induced projections with bidirectional ID mapping and crossing-edge
  reporting; weights are preserved and internal parallel edges or missing
  weights are rejected
- **Modularity score** (`modularity`, module `community`) — Newman-Girvan Q of
  a user partition on the undirected projection (networkx semantics);
  the objective maximized by the detectors below
- **Community detection** (`label_propagation_communities`, `louvain_communities`,
  module `community`) — Raghavan 2007 label propagation and Blondel 2008
  Louvain (local moving + aggregation) on the undirected projection,
  deterministic given a seed, partitions compatible with `modularity`
- `petgraph-compat` feature: `&Graph` implements petgraph's `visit` traits, so
  directed algorithms whose bounds are satisfied (toposort, SCC, reachability,
  dominators, DOT export, shortest paths: dijkstra/astar/bellman-ford/spfa/
  johnson…) run directly on a constrained multitree —
  [verified surface](docs/petgraph-compat.md) (some algorithms require compact
  ids 0..n, cf. `compact_ids()`; node ids must also be representable as
  `usize` indices — negative ids wrap — checked fail-closed by
  `Graph::check_petgraph_node_ids()`, with a readable fail-fast in the
  `NodeIndexable` impl)
- **Undirected petgraph algorithms**: `Graph::try_undirected()` returns a
  fail-closed `UndirectedAdaptor` after checking compact ids `0..n`, coherent
  adjacency/weights and a simple undirected graph. Bridges, matchings,
  coloring, spanning trees and articulation points are differential-tested
  against a native petgraph `Undirected` reference; direct undirected calls on
  `&Graph` are not supported semantics. Stable ids with holes (e.g. after
  `remove_node`) are handled by `Graph::try_undirected_compacted()`, which
  compacts a copy and maps algorithm results back to the original ids
- Manipulation: `duplicate_subtree`, `induced_subtree`, `filter`, `diff_subtrees`, `meld`,
  `link_weighted`/`edge_weight`/`unlink`, `remove_node` (stable ids, holes kept —
  like petgraph's `StableGraph`) / `compact_ids` (optional dense renumbering)
- Batch construction: `GraphBuilder` — accumulate nodes/links in a journal
  (references before declaration allowed), get a graph only after
  `validate_global()` succeeds (fail-closed, structured errors with operation
  indices); `build_with_closure()` opt-in rebuilds the transitive closure
- Atomic mutations: `Graph::transaction()` — multi-operation transactions on
  a private clone (clone-on-write MVP): `commit()` / `rollback()` /
  `commit_with(validator)` leave the original strictly unchanged on any
  error, incremental closure included; `try_compact_ids()` refuses incoherent
  input instead of silently dropping links/weights
- Validation/ops: `check_invariants`, `validate_global` (structured
  whole-graph validation, with witnesses), `has_back_edge`/`has_diamond`,
  `topological_order`, `transitive_reduction`, `canonical_hash` /
  `canonical_hash_fast` / `dfs_sequence_hash`, `random_multitree` /
  `try_random_multitree` (fail-closed generation params),
  `try_rebuild_closure` (fail-closed incremental transitive closure behind
  the O(1) link checks — validates the graph first, P0 MR 2)
- Robust import: algorithms are hardened on audited paths against incoherent
  deserialized graphs (no panic — security audit lots A+B + P0 MRs; not a
  blanket guarantee). On untrusted input run `validate_global`, then
  `try_rebuild_closure` (fail-closed) — `check_invariants` alone is weaker
- Domain helpers on the default `Node`: `status`/`backprop`, `sort_children`,
  `date` module (parsing/formatting, behind the opt-in `dates` feature —
  without it the `time` dependency is gone entirely). The grit-rs rule
  "date nodes stay rooted" is **opt-in**: wrap your constraints in
  `DateRooted` (`Graph<DateRooted<Multitree>>`) — available in all
  configurations — the default `Multitree`/`Dag` are purely structural
- Scientific grounding: every algorithm cites its source in its doc-comment;
  full, link-checked bibliography in [docs/references.md](docs/references.md)

## Documentation

Full user documentation (French) lives in [`docs/`](docs/) —
[getting started](docs/guide-demarrage.md), [architecture &
constraints](docs/architecture.md), [algorithm catalogue](docs/algorithmes.md),
[examples](docs/exemples.md), [roadmap](docs/roadmap.md). Scientific
bibliography: [docs/references.md](docs/references.md). Personal batch workflow:
[replay on a new machine](docs/rejouer-batch.md) — prerequisites, offline doctor
and paid smoke test (French). Wiki (bilingual):
https://github.com/Ciriol/mirt/wiki

## References

Key sources (full list with links in [docs/references.md](docs/references.md)):

- Furnas, G. W. & Zacks, J. (1994). *Multitrees: Enriching and Reusing
  Hierarchical Structure*. CHI'94. [doi:10.1145/191666.191778](https://doi.org/10.1145/191666.191778)
- Kirsh, D. (1994). *Celebrating Interdependence*. CHI'94.
  [PDF](https://adrenaline.ucsd.edu/kirsh/Articles/In_Process/MultiTrees.pdf)
- Dijkstra, E. W. (1959). *A note on two problems in connexion with graphs*.
  Numerische Mathematik 1, 269–271. [doi:10.1007/BF01386390](https://doi.org/10.1007/BF01386390)
- Hart, P. E., Nilsson, N. J. & Raphael, B. (1968). *A Formal Basis for the
  Heuristic Determination of Minimum Cost Paths*. IEEE TSSC 4(2), 100–107.
  [doi:10.1109/TSSC.1968.300136](https://doi.org/10.1109/TSSC.1968.300136)
- Cooper, K. D., Harvey, T. J. & Kennedy, K. (2001). *A Simple, Fast Dominance
  Algorithm*. Software: Practice and Experience 31(6), 567–573.
  [doi:10.1002/spe.185](https://doi.org/10.1002/spe.185)
- Demaine, E. D., Langerman, S. & Price, E. (2010). *Confluently Persistent
  Tries for Efficient Version Control*. Algorithmica 58(3), 505–520.
  [doi:10.1007/s00453-008-9274-z](https://doi.org/10.1007/s00453-008-9274-z)
- Lindeberg et al. (2025). *Inferring DAGs and Phylogenetic Networks from Least
  Common Ancestors*. [arXiv:2511.07965](https://arxiv.org/abs/2511.07965)
- Afshar, H. & Goodrich, M. T. *Exact Learning of Multitrees and Almost-Trees
  Using Path Queries*. [arXiv:2208.04216](https://arxiv.org/abs/2208.04216)

## Example

```rust
use mirt_core::model::{Graph, Node};

let mut g: Graph = Graph::new();
g.add_node(Node::new(1, "root"));
g.add_node(Node::new(2, "child"));
g.link(1, 2).unwrap();
assert!(g.is_ancestor(1, 2));
```

A runnable genealogical-tree example (with Graphviz DOT export) lives in
[`examples/genealogy.rs`](examples/genealogy.rs):
`cargo run --example genealogy --features petgraph-compat`

It also renders a styled SVG image (nodes colored by status) to
`docs/assets/genealogy.svg`:

![genealogy multitree](docs/assets/genealogy.svg)

A **task-plan** example (the grit-rs use case: date node + tasks with
statuses, `DateRooted<Multitree>`) renders the same way:
`cargo run --example tasks` writes `docs/assets/tasks.svg`:

![task plan](docs/assets/tasks.svg)

An interactive **ratatui TUI** is available too (dev-dependencies only, the
library stays headless) — `cargo run --example tui`, or a headless PNG
snapshot with `--shot`:

```text
cargo run --example tui -- --shot docs/assets/tui-tasks.png
```

![tui tasks](docs/assets/tui-tasks.png)

(`--demo genealogy` shows the family tree instead; the snapshot is rendered
with real glyphs when a monospace font is available, color-only otherwise.)

**Markdown vaults** (Obsidian/Logseq/clin-rs style) can be imported and
diagnosed: `cargo run --example vault_import -- <vault>` builds a
`Graph<Dag>` of the `[[wikilinks]]` (cycle-creating links are skipped and
counted), and `cargo run --example vault_health --features petgraph-compat --
<vault>` reports orphan notes, broken links (with "did you mean"
suggestions), hub notes, backlinks, and a **constraint verdict** — which
mirt constraint the vault satisfies, or how many links a `Graph<Dag>`
import would drop (the full-fidelity graph layer is then a petgraph
`StableGraph`, cycles included). Add `--json` for machine-readable output.

**IP networks**: a CIDR routing table modeled as a **prefix containment
tree** on `Graph<Multitree>` (custom payload) — `cargo run --example cidr_lpm`
demonstrates longest prefix match by tree descent (O(depth)) vs a naive
linear scan (O(n)), validated identical on 20 000 seeded random lookups,
plus the deepest common covering prefix of two hosts via
`lowest_common_ancestor` on `/32` host routes. Prefixes parse from CIDR
literals (`"10.1.2.0/24".parse::<Prefix>()`), with subnet anatomy helpers
(`broadcast`, `hosts()`, `wildcard`…), `subnets()` splitting and `summarize()` (summary route). Measured
speedup (release): ~2x at 1 000 prefixes, ~10x at 10 000. `--dot tree.dot`
exports the tree.

**Try it in your browser, nothing to install** :
[Binder](https://mybinder.org/v2/gh/Ciriol/mirt/HEAD?urlpath=lab/tree/binder/demo.ipynb)
([backup mirror](https://gesis.mybinder.org/v2/gh/Ciriol/mirt/HEAD?urlpath=lab/tree/binder/demo.ipynb) on the GESIS BinderHub if mybinder.org is down)
· [GitHub Codespaces](https://codespaces.new/Ciriol/mirt)
· **Replayable examples notebook** with inline SVG graphs: [`binder/exemples.ipynb`](binder/exemples.ipynb) — open it in the same Binder session and *Run All* (Rust/evcxr kernel, first cell compiles mirt-core ~1-3 min)

## Constraints (v0.2.0)

`Graph` is `Graph<Multitree>` by default: no cycles, no diamonds. Use
`Graph<Dag>` for a general acyclic graph where diamonds (criss-cross merges)
are allowed — then the singular `lowest_common_ancestor` is not available, use
`lowest_common_ancestors` (plural), which is defined for any DAG:

```rust
use mirt_core::constraints::Dag;
use mirt_core::model::{Graph, Node};

let mut g: Graph<Dag> = Graph::new();
// ... add nodes, then a diamond is accepted:
// g.link(1, 2); g.link(1, 3); g.link(2, 4); g.link(3, 4);  // all Ok
let lcas = g.lowest_common_ancestors(2, 3); // vec![1]
```

Migration from 0.1.0: none — `Graph` without a type parameter is still the
strict multitree; only code that named the type explicitly in a signature
needs `Graph<Multitree>`.

Migration from 0.2.x (0.3.0, breaking): `Graph::nodes` is now **private** — use
the read-only `nodes()` accessor; `LinkError`, `Status` and `SortMode` are
`#[non_exhaustive]` (add a wildcard arm when matching).

Migration from 0.3.x (0.4.0, breaking only for custom `Constraints` impls):
`Graph` is now `Graph<C = Multitree, N = Node, E = ()>` — existing
`Graph` / `Graph<Dag>` code is unchanged — and `Constraints::check_link` is
generic: `fn check_link<N: NodeData, E>(g: &Graph<Self, N, E>) -> Result<(), LinkError>`.

Migration from 0.4.x (0.5.0, breaking): the grit-rs "date node cannot be
unrooted" rule is no longer hard-coded in `validate_new_link` — the default
`Multitree` and `Dag` constraints are now purely structural, and a link whose
destination is named `YYYY-MM-DD` is accepted by default. To keep the old
behaviour, opt in with the `DateRooted` combinator:
`Graph<DateRooted<Multitree>>` (alias-free; `DateRooted<Dag>` also works).
Also, `Constraints::check_link` now receives the tentative endpoints:
`fn check_link<N: NodeData, E>(g: &Graph<Self, N, E>, origin: NodeId, dest: NodeId) -> Result<(), LinkError>`.

Migration from 0.5.x (0.6.0, breaking): `Graph` gains a 4th type parameter
`Ix: IndexType` — **default `i64`**, so existing `Graph` / `Graph<Dag>` code is
unchanged and `NodeId` is still exported (alias of `i64`). `Node`, `NodeData`,
`LinkError`, `SubtreeDiff` and `ShortestPaths` are now generic over `Ix`; custom
payloads write `impl NodeData<Ix> for MyPayload`, and `Constraints::check_link`
takes `Ix` endpoints. Implemented for `u16, u32, u64, usize, i16, i32, i64` —
use e.g. `Graph<Multitree, Node<u32>, (), u32>` for ~12 % faster hash-heavy
workloads (measured with hyperfine, n=1000).

Migration from 0.6.x (0.7.0, breaking): `Constraints::check_link` now receives
the graph **without** the tentative `origin -> dest` edge and must answer "would
adding it violate the constraint?" — built-in sets use local reachability checks
(no per-link clone). Custom constraint impls must adapt. New APIs: `remove_node`
(stable ids, holes kept) / `compact_ids` (dense renumbering), `dag_longest_path`
/ `dag_longest_path_length` / `dag_longest_path_weighted` (O(V+E), negative costs
allowed), `rebuild_closure` (incremental transitive closure — renamed to
fail-closed `try_rebuild_closure` by P0 MR 2). Perf: link
validation ~1 ms -> 164 ns/link, DAG n=1000 build 665 ms -> 39 ms wall
(hyperfine, vs petgraph 10 ms).

Patch 0.7.1 (2026-12-20): the 164 ns/link figure above was measured with an
incomplete diamond check (bug caught by a 2000-op property test); the correct
check costs **35.8 µs/link**, still ~28x faster than 0.6.x. Robustness: no more
panics on incoherent imported graphs. 53 tests.

## Performance & CI

- Link validation: **~1 ms → 35.8 µs/link** between v0.6.0 and v0.7.1 (local
  reachability checks, no per-link clone; incremental transitive closure).
  DAG n=1000 build+ops wall (hyperfine, same input as petgraph/daggy):
  **665 ms → ~56 ms** (petgraph 10.1 ms, daggy 10.3 ms).
- Full **version-by-version benchmark history** (evolution, not a leaderboard)
  on the wiki: https://github.com/Ciriol/mirt/wiki/Benchmarks
- **Security-audit fixes performance impact** (lots A+B) and follow-up
  optimization measurements: [docs/benchmarks.md](docs/benchmarks.md)
  ([FR](docs/benchmarks.fr.md))
- CI gates: `fmt --check`, `clippy -D warnings`, tests (incl. property test),
  MSRV 1.89, **cargo-deny** (licenses/bans), **cargo-audit** (RustSec),
  **cargo-semver-checks**, coverage via cargo-llvm-cov.

## mirt-core vs petgraph

mirt-core is not a petgraph competitor — it is a **constrained** layer on top of
the same ideas, and the `petgraph-compat` feature lets supported petgraph
algorithms run on a `&Graph`. When to pick which:

| Criterion | mirt-core | petgraph |
|---|---|---|
| Structural invariants | enforced **at insertion time** (`link()` returns `Err` on cycle/diamond/…) | none — free graph, invariants checked on demand by algorithms |
| Constraint sets | pluggable: `Multitree` (strict), `Dag`, combinators like `DateRooted<C>` | — (one graph type) |
| Node payload | generic `N: NodeData` (adjacency owned through the payload) | generic `N` too |
| Built-in algorithms | LCA / plural LCA, dominators, Dijkstra/A*, canonical hashes, meld, random generation, subtree diff/duplicate | wider algorithm catalogue (max flow, matchings, SCC, …) |
| Ecosystem bridge | `petgraph-compat`: supported `visit` traits + owned conversions/projections with `IdMap` | native, mature |
| Typical use | hierarchical structures with hard constraints, temporal trees (genealogy, phylogeny, chronologies) | general-purpose graphs |

## Generic payloads, weights, petgraph (v0.4.0)

Plug your own node payload by implementing `NodeData`; weights live on the
links (`link_weighted`) and feed `dijkstra`/`astar`:

```rust
use mirt_core::model::{Graph, NodeData, NodeId};
use mirt_core::Multitree;

#[derive(Clone)]
struct Task { id: NodeId, parents: Vec<NodeId>, children: Vec<NodeId> }
// impl NodeData for Task { … }

let mut g: Graph<Multitree, Task, f64> = Graph::new();
// g.add_node(...); g.link_weighted(1, 2, 3.0)?;
// let sp = g.dijkstra(1, Some(2), |a, b| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY));
// let idom = g.immediate_dominators(1);
```

For the common case, no `NodeData` impl is needed at all: `PayloadNode<T>`
(issue #82) stores the id, your payload and the adjacency lists internally, so
`Graph<Multitree, PayloadNode<MyData>, f64>` works out of the box:

```rust
use mirt_core::model::{Graph, PayloadNode};
use mirt_core::Multitree;

let mut g: Graph<Multitree, PayloadNode<String>, f64> = Graph::new();
g.add_node(PayloadNode::new(1, "root".to_string()));
g.add_node(PayloadNode::new(2, "child".to_string()));
g.link_weighted(1, 2, 3.0)?;
// g.get(2)?.payload() == "child"; adjacency readable via .parents()/.children()
```

With the `petgraph-compat` feature, `&Graph` implements petgraph's `visit`
traits, so algorithms whose bounds are satisfied run on the constrained graph:

```rust
// cargo build --features petgraph-compat
// use petgraph::algo::toposort;
// let order = toposort(&g, None).unwrap();
```

For undirected algorithms, do not call them directly on `&Graph`: use
`g.try_undirected()` to obtain a validated `UndirectedAdaptor`. The view
refuses non-compact ids, incoherent adjacency/weights and non-simple graphs
before any petgraph algorithm runs; for stable ids with holes (e.g. after
`remove_node`), `g.try_undirected_compacted()` compacts a copy and maps
results back to the original ids. See the
[compatibility guide](docs/petgraph-compat.md#undirected-algorithms--verified-through-try_undirected).

For owned `petgraph::Graph` values, the `conversion` module adds
`from_petgraph`, `to_petgraph` and `project_petgraph`, with bidirectional
`IdMap` mapping and crossing-edge reporting. Annotate the constraint type when
calling `from_petgraph` or `project_petgraph`. Internal parallel edges and
adjacency links without weights are rejected; `petgraph::StableGraph` is not
covered by this first API.

## License

MIT — same as grit-rs.
