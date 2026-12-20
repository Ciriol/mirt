# Changelog

All notable changes to mirt-core are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

🇫🇷 [Version française](CHANGELOG.fr.md)

## [0.7.1] — 2026-12-20

### Fixed
- **Incomplete diamond detection** in `validate_new_link` (introduced in 0.7.0):
  the "common ancestor" condition missed the case where the diamond's top vertex
  is the link's origin. Found by property test (2000 random operations).
- `has_back_edge` / `has_diamond` / `topological_order` no longer panic on
  inconsistent graphs (dangling links after deserialization).

### Performance
- Link validation: 164 ns → 35.8 µs after diamond check fix
  (still ~28x better than the ~1 ms before 0.7.0).

## [0.7.0] — 2026-12-20

### Added
- `remove_node(id)` — remove a node and its incident links, **stable ids**
  (gaps preserved), plus `compact_ids()` to renumber to `0..n` on demand.
- `dag_longest_path` / `dag_longest_path_length` / `dag_longest_path_weighted` —
  DAG longest path in **O(V+E)** via topological relaxation, **negative costs allowed**.
- `rebuild_closure()` — incremental transitive closure (`desc`/`anc`) maintained lazily.
- `entropy` module — H(out/in degrees) + normalized entropy + random walk entropy rate.
- `vault_import` example — import markdown vault (.md + [[wikilinks]]) into `Graph<Dag>`.

### Changed (breaking)
- `Constraints::check_link` now receives the graph **without** the tentative edge
  and answers "would adding it violate the constraint?" (local reachability checks,
  no more clone per link).

### Performance
- `validate_new_link`: ~1 ms → **164 ns** (−99.9%)
- Build + ops DAG n=1000: 665 ms → **39–57 ms**

## [0.6.0] — 2026-12-15

### Changed (breaking)
- `Graph` gains a 4th type parameter `Ix: IndexType` (default `i64`;
  existing `Graph` / `Graph<Dag>` code is unchanged).
- New `index` module: `IndexType` implemented for `u16, u32, u64, usize, i16, i32, i64`.
- `Node`, `NodeData`, `LinkError`, `SubtreeDiff`, `ShortestPaths` generic over `Ix`.

## [0.5.2] — 2026-12-15

### Documentation
- The `docs/` directory now contains the complete French user documentation,
  shipped in the crates.io package.

## [0.5.1] — 2026-12-15

### Documentation
- Bilingual README updated on crates.io (badges, petgraph comparison, genealogy example).

## [0.5.0] — 2026-12-15

### Changed (breaking)
- The "date node cannot be unrooted" rule is no longer hard-coded — default
  `Multitree`/`Dag` constraints are now **purely structural**.
  Opt-in via `Graph<DateRooted<Multitree>>`.
- `Constraints::check_link` now receives the tentative link endpoints.

## [0.4.0] — 2026-12-15

### Added
- `Graph<C = Multitree, N = Node, E = ()>`: generic node payload (`NodeData`)
  and generic edge weights.
- `link_weighted` / `edge_weight` / `unlink`; weights preserved by
  `filter`/`induced_subtree`/`transitive_reduction`.
- `shortest_path`: `dijkstra` + `astar`.
- `dominators`: `immediate_dominators` / `dominator_chain` / `dominates`.
- `petgraph-compat` feature: petgraph's `visit` traits on `&Graph`.

### Changed (breaking)
- `Constraints::check_link` generic over `N`/`E`.

## [0.3.0] — 2026-12-15

### Changed (breaking)
- `Graph::nodes` is now private; use the read-only `nodes()` accessor.

### Added
- `#[non_exhaustive]` on `LinkError`, `Status`, `SortMode`.
- `#[must_use]` on pure queries; `filter(impl Fn)`; `PartialEq/Eq` for `Graph`.
- `[lints]` in Cargo.toml (missing_docs, unsafe_code=forbid, clippy unwrap_used=deny).

## [0.2.0] — 2026-12-14

### Added
- `Graph<C: Constraints = Multitree>`: strict multitree by default, `Graph<Dag>`
  for general acyclic graphs.
- `lowest_common_ancestors` (plural) for any DAG; singular LCA reserved for strict.
- `random_dag` generator.

## [0.1.0] — 2026-12-18

### Added
- Extracted from grit-rs: strict multitree (no cycles, no diamonds).
- `model.rs` + 16 functions + `random.rs` + `date.rs` + `sort.rs`.
- First crates.io publication.

[0.7.1]: https://github.com/Ciriol/mirt/releases/tag/v0.7.1
[0.7.0]: https://github.com/Ciriol/mirt/releases/tag/v0.7.0
[0.6.0]: https://github.com/Ciriol/mirt/releases/tag/v0.6.0
[0.5.2]: https://github.com/Ciriol/mirt/releases/tag/v0.5.2
[0.5.1]: https://github.com/Ciriol/mirt/releases/tag/v0.5.1
[0.5.0]: https://github.com/Ciriol/mirt/releases/tag/v0.5.0
[0.4.0]: https://github.com/Ciriol/mirt/releases/tag/v0.4.0
[0.3.0]: https://github.com/Ciriol/mirt/releases/tag/v0.3.0
[0.2.0]: https://github.com/Ciriol/mirt/releases/tag/v0.2.0
[0.1.0]: https://github.com/Ciriol/mirt/releases/tag/v0.1.0
