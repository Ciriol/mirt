<h1 align="center"><img src="docs/assets/branding/mirt-logo.svg" alt="mirt-core" width="360"></h1>

<p align="center"><i>MIRT — <b>M</b>ultitree <b>I</b>s a <b>R</b>ecursive <b>T</b>ree</i></p>

<p align="center">🇬🇧 <b>English</b> &nbsp;·&nbsp; 🇫🇷 <a href="README.fr.md">Français</a></p>

<p align="center">
  <a href="https://codespaces.new/Ciriol/mirt"><img src="https://github.com/codespaces/badge.svg" alt="Open in GitHub Codespaces"></a>
</p>

<p align="center">
  <a href="https://crates.io/crates/mirt-core"><img src="https://img.shields.io/crates/v/mirt-core.svg" alt="crates.io version"></a>
  <a href="https://docs.rs/mirt-core"><img src="https://docs.rs/mirt-core/badge.svg" alt="docs.rs"></a>
  <a href="https://github.com/Ciriol/mirt/actions/workflows/ci.yml"><img src="https://github.com/Ciriol/mirt/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://mybinder.org/v2/gh/Ciriol/mirt/HEAD?urlpath=lab/tree/binder/demo.ipynb"><img src="https://mybinder.org/badge_logo.svg" alt="Launch Binder"></a>
  <a href="https://codecov.io/gh/Ciriol/mirt"><img src="https://codecov.io/gh/Ciriol/mirt/branch/master/graph/badge.svg" alt="codecov"></a>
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

> In Rust, we love that the compiler stops us from writing invalid states. Yet
> as soon as we manipulate graphs — family trees, task dependencies, network
> routing or knowledge bases — we fall back on permissive structures where a
> single link can silently create a cycle or corrupt the topology.
>
> **mirt-core** solves this problem: it is a library of multitrees and
> constrained DAGs, fail-closed by default, which guarantees your structural
> invariants on every mutation while staying plugged into the petgraph
> ecosystem.

## Features

- **Constrained graph model**: in-memory `Graph`, generic over its **link
  constraints** (`Graph<C: Constraints = Multitree>` — strict multitree by
  default, cycles/diamonds rejected at insertion), its **node payload**
  (`N: NodeData = Node`) and its **edge weight** (`E = ()`); `Graph<Dag>` for a
  general acyclic graph, `Graph<Multitree, MyPayload, f64>` for weighted use
- **Query & path algorithms**: ancestry (`is_ancestor`, `paths_between`,
  `common_ancestors`), lowest common ancestor (singular on strict multitrees —
  smallest id, unique only with a single root per component — plural on any
  DAG), shortest (`dijkstra`, `astar`) and **longest in O(V+E)**
  DAG paths (negative costs allowed), **dominators**
- **Centralities & communities**: betweenness, closeness, harmonic and degree
  centralities; modularity score, label propagation and Louvain detection
- **Structural measures & enumeration**: k-core / clustering / transitivity on
  the undirected projection, path counting, topological sorts, antichains and
  chain covers (Dilworth), set operations (`union`, `intersection`,
  `difference`), atomic `contract_nodes`
- **Manipulation & atomic mutations**: `duplicate_subtree`, `induced_subtree`,
  `filter`, `meld`, `remove_node` (stable ids) / `compact_ids`, and
  `Graph::transaction()` (clone-on-write, commit/rollback)
- **Fail-closed imports & batch construction**: `GraphBuilder` (deferred
  whole-graph validation), node-link JSON and GraphML readers, constraint
  auto-classification and routed imports, raw-structure classification
- **petgraph integration** (feature `petgraph-compat`): `visit` traits on
  `&Graph`, validated undirected views (`try_undirected` /
  `try_undirected_compacted`), owned conversions and projections with `IdMap`
- **Validation, hashing & generation**: `validate_global` / `check_invariants`,
  exact canonical forms (`CanonicalForm` / `canonical_form`, unweighted and
  budgeted), `canonical_hash`, WL fingerprints (`wl_fingerprint` /
  `wl_fingerprint_fast`), fail-closed random generation
  (`try_random_multitree`), incremental transitive closure
  (`try_rebuild_closure`), atomic and globally validated payload mutation
  with an explicit independent deep-clone callback, preserving the closure
  (`Graph::update_payload`, chantier A3-3)
- **Domain helpers**: `status`/`backprop`, `sort_children`, `date` module behind
  the opt-in `dates` feature, `DateRooted<C>` combinator (the grit-rs
  "date nodes stay rooted" rule, opt-in)
- **Scientific grounding**: every algorithm cites its source in its
  doc-comment; full link-checked bibliography in
  [docs/references.md](docs/references.md)

**Hashing contracts:** `canonical_form` returns an exact form for an unweighted
directed graph colored by `NodeData::label_hash`; compare forms for exact
equality of that representation. `canonical_hash` returns a `Result<u64>` and
can still collide or vary across toolchains. `wl_fingerprint*` are faster WL
diagnostics, not canonical forms or isomorphism proofs. Label hashes can
collide, canonicalization has exponential worst-case complexity with a work
budget and a 2048-node cap, and none of these values is a cryptographic or
persistent identifier guaranteed across toolchains.

Full API catalogue: [https://docs.rs/mirt-core](https://docs.rs/mirt-core).

## Documentation

Full user documentation lives in [`docs/`](docs/) — English:
[getting started](docs/en/quickstart.md), [architecture &
constraints](docs/en/architecture.md), [docs index](docs/en/README.md),
[visual identity](docs/en/branding.md); other guides are French-first ([algorithm catalogue](docs/algorithmes.md),
[examples](docs/exemples.md), [roadmap](docs/roadmap.md)). Scientific
bibliography: [docs/references.md](docs/references.md). Wiki (bilingual):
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

For bulk construction, `GraphBuilder` accumulates nodes/links in a journal
(references before declaration allowed) and returns a graph only after
`validate_global()` succeeds — fail-closed, with structured errors carrying the
offending operation index:

```rust
use mirt_core::model::Node;
use mirt_core::GraphBuilder;

let mut b: GraphBuilder = GraphBuilder::new();
b.add_node(Node::new(1, "root"))?;
b.add_node(Node::new(2, "child"))?;
b.link(1, 2); // endpoints may be declared later; checked at build()
let g = b.build()?; // Err(BuildError) if the graph violates the constraints
```

For serialized input that must also satisfy whole-graph rules, use
`Graph::deserialize_validated(deserializer)` when `C: GlobalConstraints`. It
performs the same serde v2 reconstruction as `Deserialize`, then runs
`validate_global()` (structural checks plus `C::check_global`). The existing
`Deserialize` implementation remains backward-compatible with its
`C: Constraints` bound; custom global-only rules are enforced by the new
helper or by an explicit `validate_global()` call.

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
linear scan (O(n)), checked identical on 20 000 seeded random lookups at
runtime (`check_correctness` prints the mismatch count) plus a 12 000-query
automated test (`examples/demos/cidr.rs`),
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

`Graph` is `Graph<Multitree>` by default: no cycles, no diamonds. Trees and
forests are special cases of `Multitree`: a tree is a connected multitree with
a single root and at most one parent per node, and a forest is a multitree
whose components are trees — several roots are allowed, connectivity is not
required. Unique paths hold between *comparable* nodes; with several roots, two
nodes may have several incomparable lowest common ancestors — the singular
`lowest_common_ancestor` then returns the smallest-id one, use
`lowest_common_ancestors` (plural) for the full set. Use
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

Breaking changes between releases are documented version by version in
[CHANGELOG.md](CHANGELOG.md) — see the « Changed (breaking) » entries, which
include migration notes from 0.1.0 to 0.19.0.

## Performance & CI

- **Batch construction with `GraphBuilder`** (fail-closed): accumulate
  nodes/links in a journal (references before declaration allowed) and get a
  graph only after `validate_global()` succeeds — an invalid graph is never
  exposed. This defers the strict per-link validation (~35.8 µs/link, v0.7.1
  measurement: local reachability checks, no per-link clone; current documented
  measure ~4.5 µs/link, see `src/constraints.rs`) to a single
  whole-graph pass. On a dense DAG n=1000 the builder is order-independent
  (~15 ms), while checked link-by-link swings from 5.6 ms (forward order) to
  **856 ms** (reverse order) — see [docs/benchmarks.md](docs/benchmarks.md):
  prefer the builder for bulk imports, keep incremental `link()` for one-off
  or forward-ordered edits.
- DAG n=1000 build+ops wall (hyperfine, same input as petgraph/daggy):
  **665 ms → 39–57 ms** between v0.6.0 and v0.7.0 (petgraph 10.1 ms, daggy
  10.3 ms — wiki history).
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
| Node payload | generic `N: NodeData` (built-in `PayloadNode<T>` wrapper or custom struct) | generic `N` too |
| Built-in algorithms | LCA / plural LCA, dominators, Dijkstra/A*, canonical forms and WL fingerprints, meld, random generation, subtree diff/duplicate | wider algorithm catalogue (max flow, matchings, SCC, …) |
| Ecosystem bridge | `petgraph-compat`: supported `visit` traits + owned conversions/projections with `IdMap` | native, mature |
| Typical use | hierarchical structures with hard constraints, temporal trees (genealogy, phylogeny, chronologies) | general-purpose graphs |

## Generic payloads, weights, petgraph (v0.4.0)

For the common case, no `NodeData` impl is needed at all: `PayloadNode<T>`
stores the id and your payload — the adjacency lists live in the graph
itself (chantier A2, `Graph::adj`), readable via `Graph::children(id)` /
`Graph::parents(id)` — so `Graph<Multitree, PayloadNode<MyData>, f64>` works
out of the box. Weights live on the links (`link_weighted`) and feed
`dijkstra`/`astar`:

```rust
use mirt_core::model::{Graph, PayloadNode};
use mirt_core::Multitree;

let mut g: Graph<Multitree, PayloadNode<String>, f64> = Graph::new();
g.add_node(PayloadNode::new(1, "root".to_string()));
g.add_node(PayloadNode::new(2, "child".to_string()));
g.link_weighted(1, 2, 3.0)?;
// g.get(2)?.payload() == "child"; adjacency readable via g.parents(2)/g.children(2)
```

For custom layouts or zero-overhead embedding, implement `NodeData` directly
on your struct — since chantier A2 the trait is reduced to identity and
labelling hooks (`id`, `set_id`, `is_date_node`, `label_hash`); adjacency is
never carried by the payload:

```rust
use mirt_core::model::{Graph, NodeData, NodeId};
use mirt_core::Multitree;

#[derive(Clone)]
struct Task { id: NodeId, title: String }
// impl NodeData for Task { fn id(&self) -> NodeId { self.id } … }

let mut g: Graph<Multitree, Task, f64> = Graph::new();
// g.add_node(...); g.link_weighted(1, 2, 3.0)?;
// let sp = g.dijkstra(1, Some(2), |a, b| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY));
// let idom = g.immediate_dominators(1);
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
