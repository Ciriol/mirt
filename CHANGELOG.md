# Changelog

All notable changes to mirt-core are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

🇫🇷 [Version française](CHANGELOG.fr.md)

## [Unreleased]

### Added

### Changed

### Fixed

## [0.19.0] — 2026-12-31

### Added
- *(tests)* Broaden the exact canonical-form oracle: all 65,536 graphs on 4
  nodes with every assignment of two labels, 24 deterministic 5/6-node graphs
  with six renumberings each, four multi-component fixtures, and
  completeness/uniqueness checks for brute-force permutations through 6 nodes.
  The full `canonical_form` integration target remains about 4 s in debug.

### Changed
- *(model)* **BREAKING (pre-1.0):** `Graph::update_payload` now has the
  signature `update_payload(id, deep_clone, update)` and no longer requires
  `N: Clone`. The caller-supplied `deep_clone` callback must return an
  independent candidate; a shallow `Clone` of payloads containing
  `Rc<RefCell<_>>`, `Rc<Cell<_>>` or `Arc<Mutex<_>>` does not satisfy the
  atomicity contract. Existing callers whose `Clone` implementation is
  genuinely deep can pass `Clone::clone`. Passing a shallow callback remains
  a contract violation; independence is not enforceable by the type system.
  This makes the deep-copy precondition explicit instead of assuming it from
  `N: Clone`, superseding
  the contract described in `[0.18.0]`. Regression tests cover identity and
  validation rejection, update and validation panics, unknown ids, and
  non-`Clone` payloads.

### Fixed

- *(model)* **MAJOR fix — duplicate node ids in the serde wire format are
  now refused** (2026-12-31 maintainer review): the derived `HashMap`
  deserialization of `GraphWire.nodes` silently kept the last payload on a
  duplicate JSON key, so `try_add_node` never saw the duplicate and the
  documented « duplicate id refused » contract was violated for both
  `Deserialize` and `deserialize_validated`. The wire deserializer now
  refuses any duplicate id immediately (`ValidationError::DuplicateId`)
  before reconstruction; the wire format is unchanged. Regression tests on
  both APIs.

## [0.18.0] — 2026-12-31

### Added
- *(model)* `Graph::deserialize_validated(deserializer)` — backward-compatible,
  opt-in deserialization helper for `C: GlobalConstraints`. It reuses the
  existing serde v2 per-node/per-link reconstruction, then runs
  `validate_global()` (structural checks plus `C::check_global`) and maps
  failures through `serde::de::Error::custom`. The existing `Deserialize`
  implementation keeps its `C: Constraints` bound. Public integration tests
  pin a custom global-only rule, compatibility with constraints that do not
  implement `GlobalConstraints`, and a valid graph round-trip.
- *(model)* **BREAKING (pre-1.0, unreleased API):** `Graph::update_payload(id, update)`
  — **atomic, globally validated** payload mutation on a private candidate (`N: Clone`,
  `C: GlobalConstraints`). Identity changes and constraint violations return
  `PayloadUpdateError` and leave nodes, adjacency, weights and the incremental
  closure strictly unchanged; an unknown id returns
  `PayloadUpdateError::NodeNotFound` without running the closure. Successful
  edits preserve the closure, and `label_hash` changes still affect
  `wl_fingerprint` (labels are part of the colored representation, so also
  the exact `canonical_form`). `NodeData` hooks are now explicitly documented as
  deterministic and free of shared payload side effects. The new
  `GlobalConstraints::check_payload_update` hook
  defaults to full `validate_global` for external constraints; built-ins use
  their fresh-closure validity certificate, with full validation on stale
  graphs. Intra-run Criterion bench (2026-12-31, 100 samples): edit +
  `validate_new_link` takes **21.46 µs vs 192.79 µs** for `get_mut`
  (**~9.0× faster**). 6 unit tests + 9 public integration tests.
- *(model)* `Graph::children(id)` / `Graph::parents(id)` — public read-only
  adjacency accessors (chantier A2, note vault 126), replacing the
  payload-level `Node::children()` / `Node::parents()` / `PayloadNode` ones.
  Empty slice for an unknown id, never panics.
- *(branding)* Original visual identity: vector and reverse logos, a seven-color
  core CSS palette, the vegetal Gorgone logo inspired by *Paramuricea clavata* with
  two species accents, bilingual usage guides, and a 1280×640 GitHub social
  card. Self-contained assets are covered by portability and WCAG contrast tests.
- *(tests)* **Anti-drift probe: agreement of the two deliberately distinct
  diamond detectors (note vault 125)** — new test module
  `lot_diamond_agree_tests` (`src/model.rs`, pure test additions) pins the
  agreement between `link_creates_diamond` (per-link, ancestor×descendant
  set intersection, used by `Multitree::check_link`) and `find_diamond`
  (global, root-anchored 3-colour DFS, used by `check_global` /
  `check_invariants`), which no test pinned before: a fix applied to one
  detector without the other (drift) would go undetected.
  `diamond_detectors_agree_on_seeded_multitrees` probes 2760 candidate
  pairs over 24 seeded `random_multitree` graphs (diamond-free by
  construction, precondition asserted; acyclic additions only —
  `check_link`'s contract domain, cycle checked before diamond), and
  `diamond_detectors_agree_on_classic_fixtures` pins hand-built fixtures
  (chain/tree/disjoint chains + documented exclusion of cyclic
  candidates). Test-only change; produced by a 2-agent batch pipeline
  (write + readonly verification), then extended per maintainer
  arbitration (2026-12-29): a fresh-closure variant
  (`diamond_detectors_agree_on_seeded_multitrees_fresh_closure`, after
  `try_rebuild_closure()`) now also pins the **closure-fresh path** of
  `link_creates_diamond` — the production fast path after an explicit
  rebuild — closing the limit documented at delivery, and a lower bound
  on the probed-pair count (`>= 2000`) guards against silent coverage
  collapse.
- *(tests)* **Axe 2 anti-drift probes (note vault 124)** —
  `try_transitive_reduction_first_witness_deterministic`
  (`tests/p1_fallible_variants.rs`) pins the deterministic first
  `MissingWeight` witness of `try_transitive_reduction` with multiple
  weightless links (mirror of `try_filter_error_witness_is_deterministic`),
  and `union_inline_copy_normalizes_key_id_mismatch` (`src/model.rs`,
  `lot_b_regression_tests`) pins the key/id normalization (`set_id` from
  the map key) of `union`'s deliberately inline node-copy loop. Test-only
  changes; produced by a 2-agent batch pipeline (write + readonly
  verification including a path_to/dag_longest_path contract re-check:
  no confusion found).
- *(tests)* **Anti-drift contract tests for the deliberately distinct pairs
  (note vault 124, Axe 1)** — `filter_defaults_weight_on_weightless_kept_link`,
  `transitive_reduction_defaults_weight_on_weightless_kept_edge` and
  `infallible_defaults_vs_fallible_refuses_same_input` in
  `tests/p1_fallible_variants.rs` pin the **infallible** side of the P1 debt
  (note 106): on incoherent input the infallible variants keep the weightless
  link and default its weight to `E::default()`, while the fail-closed
  variants refuse with `MissingWeight`. Only the fail-closed side was pinned
  before; a future refactor unifying the behaviours now fails these tests.
  Produced by a 2-agent batch pipeline (write + independent readonly
  verification), diff reviewed and tests re-run by the orchestrator.
- *(examples)* `examples/bench_topological_order.rs` — reference benchmark
  for `Graph::topological_order` (shapes `antichain`/`chain`/`random`,
  order-sensitive checksum `acc`, `first5` emission preview and `valid`
  topological-validity self-check), used for the before/after measurements
  of the Kahn min-heap fix.
- *(model)* `classify_raw_structure(nodes, links)` — public raw-input
  counterpart of `Graph::classify_constraints()`, with deterministic
  Multitree/Dag/Cyclic classification and witnesses. The classifier is
  tolerant (undeclared endpoints are added and duplicates deduplicated);
  `GraphBuilder` remains the fail-closed construction API.
- *(conversion)* `from_petgraph`, `to_petgraph`, `project_petgraph`, `IdMap`,
  `Projection`, `BoundaryEdge` and `ConversionError` (feature
  `petgraph-compat`) — fail-closed owned `petgraph::Graph` conversions in both
  directions and induced projections with bidirectional ID mapping and
  crossing-edge reporting. Payload ids define mirt ids and weights are
  preserved; internal parallel edges and adjacency links without weights are
  rejected instead of being silently dropped. `petgraph::StableGraph` is not
  covered by this first API.
- *(petgraph-compat)* `Graph::try_undirected()` + `UndirectedError` —
  fail-closed undirected view backed by petgraph's `UndirectedAdaptor`.
  Validation requires compact ids `0..n`, coherent adjacency/backlinks and
  weights, and a simple undirected graph (no self-loops, duplicates or
  reciprocal pairs) before any algorithm runs. Bridges, bipartiteness/cycles,
  greedy and maximum matching, DSATUR, Kruskal/Prim spanning trees and
  articulation points are differential-tested against native petgraph
  `Undirected` references, including all 64 four-node simple graphs with two
  weight modes and deterministic seeded five/six-node cases. A Criterion
  benchmark (`benches/undirected.rs`) records the validation cost.
- *(petgraph-compat)* `Graph::try_undirected_compacted()` +
  `CompactedUndirected` — convenience counterpart of `try_undirected()` for
  stable ids with holes (e.g. after `remove_node`): clones the graph,
  renumbers the copy densely to `0..n` (strict `try_compact_ids()`,
  incoherent input refused rather than dropped), runs the same fail-closed
  validation and returns the owned copy plus bidirectional id maps
  (`view()`, `to_original()`, `to_compact()`, `id_map()`,
  `compacted_graph()`). The original graph is left unchanged and error
  witnesses stay in the original id space. Differential-tested on a holed
  fixture against a native `Undirected` reference, plus refusal witnesses,
  generic ids, `Clone` non-`Copy` weights and compact/empty inputs.
- *(model)* **`try_filter` / `try_transitive_reduction` — fail-closed
  variants** (P1 plan, MR P1-3 `agent/feat-p1-fallible-variants`): fallible
  counterparts of the infallible `filter` / `transitive_reduction`, whose
  defaulting behaviour on incoherent input was documented debt from the
  MR 1 bounded sweep. A kept link without a weight entry returns
  `LinkError::MissingWeight { origin, destination }` and a rejected
  re-application propagates its `LinkError` (`Cycle`, `NodeNotFound`, …)
  instead of inventing `E::default()` or ignoring the error. Nodes and
  children are re-applied in sorted order so the first error witness is
  deterministic. The infallible signatures are unchanged (documented
  contract); the try_ variants add no `C: GlobalConstraints` bound and do
  not replace `validate_global` (structural checks remain its job). Tests:
  `tests/p1_fallible_variants.rs` (public `get_mut`-bypass probes) plus
  crate-internal unit tests (weighted-cycle and dangling-child fixtures,
  deterministic-witness check).
- *(model)* **`Graph::try_add_node` — validated insertion** (P1 chantier A1,
  `agent/refactor-p1a-node-hardening`, plan note 116): refuses a duplicate id
  (new `ValidationError::DuplicateId`) and a payload with pre-filled
  adjacency (`ValidationError::UnexpectedAdjacency`, from MR 1), leaving the
  graph strictly unchanged on error; on success delegates to `add_node`
  (closure invalidation included). Also new `Node::parents()` /
  `Node::children()` read-only getters (the fields are now private — see
  Changed). *(Superseded by chantier A2 below: the payload no longer carries
  adjacency, so the `UnexpectedAdjacency` refusal is vacuous — documented in
  `src/model.rs` — and the `Node::parents()`/`Node::children()` getters were
  removed; adjacency is read via `Graph::parents(id)`/`Graph::children(id)`.)*
- *(tests)* **Lot 2 testgen (C3+C4, note 119)** — 13 new tests: `natural_cmp`
  edge cases in `src/sort.rs` (long digit runs compared as strings — no
  overflow past `u64::MAX`, numbers-before-text at any chunk position,
  non-ASCII digits treated as text, case-sensitive text runs, leading-zero
  variants), dominator coverage in `src/dominators.rs` (absent root, isolated
  root, fully isolated component, multiple roots sharing a child, deep
  `intersect_dom` walk with a root shortcut edge), and public `sort_children`
  integration tests in `tests/model.rs` (`SortMode::Id` / `Name` / `Status`).
- *(model)* **`PayloadNode<T, Ix = i64>`** (issue #82, point 1) — generic node
  wrapper that stores `id` and the user payload `T` and implements
  `NodeData<Ix>`, so a custom payload needs no hand-written `NodeData` impl.
  Payload accessors: `payload()`, `payload_mut()`, `into_payload()`, plus
  `Deref`/`DerefMut` to `T`; adjacency is mutated only through
  the validated `Graph::link`/`unlink` (same rule as `Node`). Documented
  defaults: `is_date_node()` is `false` (a generic payload is never a date
  node — use the domain `Node` with `DateRooted` when date nodes matter) and
  `label_hash` stays structure-only. Unit tests in `src/model.rs`
  (`payload_node_tests`), public integration test in
  `tests/generic_payload.rs` (`payload_node_wrapper_end_to_end`).
  *(Chantier A2 below moved adjacency out of all payloads into `Graph::adj`:
  an earlier revision of this entry described `PayloadNode` as storing the
  `parents`/`children` adjacency internally and as leaving `Node`/`Graph`
  unchanged — no longer true; `PayloadNode` now stores only `id` + payload.)*
- *(date)* **`date::scale` — semantic zoom on dates (PoC, additive, behind the
  `dates` feature)** — new `Scale` (Nano…MegaYear) and `Stamp` (`Day` /
  `Instant` / `Deep`) carrying the declared precision as metadata:
  `Stamp::parse` infers the scale (`2026`, `2026-W03`, `2026-01-15`,
  `...T14:30:45.123`, `65 Ma`, GEDCOM modifiers), `project(scale)` expands to
  a coarser scale as a range (never invents finer precision), `format_at`
  displays at a chosen zoom, `PartialOrd` orders by lower bound within a
  variant (cross-variant incomparable). Deep time uses years before 1950
  (BP/ka/Ma), outside `time::Date` (±9999 years). No existing behavior
  change; 10 unit tests.

- *(ci)* **testwash anti test-washing guard** (PR #127, testwash v0.21.0
  pinned by SHA + `verify-provenance`): CI job on every PR diff, batch-kit
  `TESTWASH` guard and prek hook; blocks weakened/skipped/removed tests and
  CI tampering. Reviewed migrations are recorded append-only in the
  `.testwash-baseline.json` ratchet (any *new* weakening stays blocked).
- *(ci)* **Repo tooling & secrets hardening** — prek hook standard
  (replacing lefthook), betterleaks secret scanning in CI/pre-commit,
  sops-encrypted API keys in batch `load_api_key` (parsed, not sourced),
  batch-kit hardening: multi-agent isolation guards, global exit codes,
  key-leak scan, offline replay guide + `doctor`.
- *(examples)* **Real-use-case demos** — `examples/ga_lineage.rs`
  (genetic-algorithm lineage as a `Dag`, PR #106) and
  `examples/loop_export.rs` (independent loops toward a cluster, PR #107),
  with cross-review.

### Changed
- *(model)* **BREAKING (pre-1.0): complete canonical forms and explicit WL
  APIs** — `canonical_hash_fast` is removed. The previous WL implementations
  are now `wl_fingerprint` and `wl_fingerprint_fast`, explicitly non-canonical
  fingerprints. New `canonical_form` / `canonical_form_with_limit` return
  `Result<CanonicalForm, CanonicalError>` for unweighted (`E = ()`)
  label-hash-colored directed graphs using individualization-refinement.
  `canonical_hash` / `canonical_hash_with_limit` return `Result<u64, _>` over
  that form; compare forms for exact representation equality because `u64`
  and label hashes can collide and values are not stable across toolchains.
  The default work budget (100M units counting search states, refinement
  signature entries, transposition comparisons and form cells — not just
  states) plus a 2048-node cap (`MAX_CANONICAL_NODES`, rejected before any
  dense allocation) handle exponential worst cases and memory exhaustion
  without a silent WL fallback. Weakly connected components are canonized
  independently and their forms sorted; the smallest non-singleton color
  cell is individualized first — both decisions are isomorphism-invariant.
  `CanonicalError::StateLimitExceeded` is renamed `WorkLimitExceeded` and
  `DEFAULT_CANONICAL_STATE_LIMIT` becomes `DEFAULT_CANONICAL_WORK_LIMIT`. Callers, tests and benchmarks are migrated; C8 vs 2×C4
  is distinguished by `CanonicalForm`, while the WL canary remains. This
  supersedes the earlier Unreleased `canonical_hash*` entries below; public
  signatures and hash values break intentionally.
- *(model)* `Graph::get_mut` is now `#[deprecated]` (non-breaking): use
  `Graph::update_payload`, which preserves the incremental closure.
  `get_mut` keeps its conservative invalidation (`closure_valid = false`)
  and remains available; internal call sites, tests and examples migrated
  to `update_payload`.
- *(model)* **BREAKING (pre-1.0, authorized by batch task `wl-bidir-impl`,
  2026-12-29): `canonical_hash` / `canonical_hash_fast` now use bidirectional
  1-WL** — colour refinement hashing, at each round, the node's colour
  together with the **sorted colours of its parents and of its children**
  (`next[v] = H(color[v], parents, children)`), instead of children only.
  `canonical_hash` iterates up to `n` rounds (n = node count, defensive
  fixpoint break kept); `canonical_hash_fast` runs exactly 2 rounds and no
  longer reuses `bottom_up_labels` (both share the new private helper
  `wl_bidir_colors`). **All hash values returned by these two functions
  change** (breaking pre-1.0); `dfs_sequence_hash` and `bottom_up_labels` are
  unchanged. Motivation (audit 2026-12-29): the children-only refinement was
  not adequate — counter-example at n=4 (`{1→3, 2→3, node 4 isolated}` vs
  `{1→4, 2→3}`, same hash, non-isomorphic: in-degree multisets [0,0,0,2] vs
  [0,0,1,1]) and 70 collisions for n≤6 by exhaustive enumeration; the
  bidirectional WL gives 0 collisions at n≤6 with the invariance under id
  renumbering preserved (validated by exhaustive enumeration, identical
  names = worst case). Documented WL-1 limit: no 1-WL variant is adequate in
  general — the biregular n=8 pair (alternating C8 vs 2×C4) collides for
  every WL-1; pinned as a canary test in `tests/hash_wl.rs`, together with the
  n=4 regression test and the id-renumbering invariance test. Rustdoc of both
  functions updated accordingly: the « WL-1 adequate on multitrees » claim and
  the arXiv:2208.04216 reference were removed from `canonical_hash` (that
  paper is about path-query learning, not supportive); reference is now
  Weisfeiler & Lehman 1968.
- *(model)* **BREAKING — adjacency moves from the payload into `Graph`**
  (chantier A2, note vault 126): the `parents`/`children` lists leave `Node`
  and `PayloadNode` (fields and inherent methods `parents()`/`children()`/
  `is_root()`/`is_leaf()` removed) and live in a new private
  `Graph::adj: HashMap<Ix, Adj>` with a dense invariant (one entry per node).
  The `NodeData` trait is reduced to `{ id, set_id, is_date_node, label_hash }`
  — custom payloads no longer implement adjacency mutators. Read adjacency
  with the new public `Graph::children(id)` / `Graph::parents(id)` (empty
  slice for unknown ids, never panics). The inherent `Node::is_date_node()`
  is removed — the `NodeData::is_date_node` hook is unchanged. `get_mut` is
  now payload-only (still conservatively invalidates the closure; documented
  low-level until chantier A3 `update_payload`). Tests with incoherent
  fixtures moved from `tests/` to crate-internal `#[cfg(test)]` modules
  using the `adj_mut_raw` bypass (arbitrage #5).
- *(model)* **BREAKING — serde wire format v2** (chantier A2, note vault 126):
  the derived format (adjacency inside payloads + tuple-keyed weight map,
  rejected by serde_json) is replaced by `nodes` (id → payload, sorted by id)
  + `links` (`{origin, dest, weight}` records sorted by `(origin, dest)`) —
  deterministic output. `Deserialize` is **fail-closed**: the graph is rebuilt
  through the validated paths (`try_add_node` + `link_weighted`), so
  incoherent input (duplicate id, link to unknown id, cycle, diamond under
  `Multitree`, payload id ≠ map key) is refused with a structured error, and
  the incremental closure stays **dormant** after import (call
  `try_rebuild_closure` explicitly; maps carry only the empty per-node entries
  `add_node` inserts). `Serialize` is fail-closed too: a link without a weight
  entry (incoherent graph) fails with `MissingWeight` instead of being
  silently dropped.
- *(validation)* `ValidationError::UnexpectedAdjacency` is kept (for
  `#[non_exhaustive]` enum compatibility) but is now **vacuous**: payloads
  cannot carry adjacency anymore, so no code path returns it (chantier A2,
  note vault 126, arbitrage #3).
- *(model)* **MR-6c élargi (note 119 G3): set-operation rebuild loops
  mutualized** — `union`/`intersection`/`difference` now share the private
  helpers `copy_ids_into` (node-copy body, byte-for-byte identical in
  `intersection`/`difference`; `union` keeps its own loop inline — it
  iterates `other` into a `self.clone()` base) and
  `reapply_edges_fail_closed` (sorted fail-closed re-application tail shared
  by all three; `union` passes `weights_source = other` and maps the error
  into `UnionError::InvalidLink` at its call site). The edge-SELECTION loops
  stay inline (they encode the set semantics). Behavior unchanged; two new
  regression tests (`copy_ids_into_normalizes_key_and_skips_missing`,
  `reapply_edges_fail_closed_sorts_before_first_error`). Together with
  MR-6c strict, finding G3 is now fully covered except the deliberately
  distinct loops (`meld`/`duplicate_subtree` in-place mutations,
  `compact_ids` renumbering).
- *(model)* **`lowest_common_ancestor` is now deterministic: smallest-id LCA**
  (plan note 2026-12-29, multi-root LCA). Unique paths only hold between
  *comparable* nodes, so with several roots (forests are valid multitrees)
  two nodes can have several incomparable lowest common ancestors — in
  `1→3, 1→4, 2→3, 2→4`, both 1 and 2 are LCAs of 3 and 4. The singular API
  used to return the first LCA found by the upward BFS (link-insertion-order
  dependent); it now returns the **smallest-id** LCA via a level-order BFS
  (all LCAs sit at the same BFS depth), matching
  `lowest_common_ancestors(a, b).first()`. No measurable perf change
  (`lowest_common_ancestor (n=1000)`: 17.06 µs → 17.13 µs, −1 %). Use
  `lowest_common_ancestors` (plural) for the full set. New regression tests:
  `tests/lca_multi_root.rs`.
- *(model)* **MR-6c (note 119 G3): sub-graph rebuild loops mutualized** —
  the byte-for-byte identical node-copy loop of `filter`/`try_filter` and
  `transitive_reduction`/`try_transitive_reduction` is now shared through
  the private helpers `copy_nodes_into`/`copy_all_nodes_into`, and the
  transitive-reduction redundancy check through `edge_is_redundant`. The
  re-link loops intentionally stay inline (documented at each call site):
  they differ in iteration order (HashMap vs sorted, for a deterministic
  first-error witness) and in error/weight policy (ignore + `E::default()`
  fallback vs fail-closed `MissingWeight`). Behavior unchanged; new
  regression test `edge_is_redundant_diamond_and_missing_origin`.
  The `union`/`intersection`/`difference` rebuild loops are out of this
  MR's scope (follow-up).
- *(ci)* **Checked-feature test matrix** — new `test / checked features`
  job runs `cargo test` + examples with
  `dates,node-link-json,graphml,petgraph-compat` **without** `unchecked`:
  the `tests/io.rs`, `tests/graphml.rs`, `tests/model.rs`,
  `tests/petgraph_compat.rs` and `tests/undirected.rs` suites, which are
  cfg-gated out by `--all-features`; before this matrix, the pre-existing
  suites ran in **no** CI job. A `cargo nextest list` guard fails the job if
  any of these suites silently lists zero tests. The checked job also runs
  Clippy on all targets so these cfg-gated suites are linted (`--all-features`
  activates `unchecked` and cfg-gates them out). The stable `test` job
  additionally runs default-feature `cargo test` and doc builds under
  both default and checked features; the MSRV job runs the checked
  configuration too; coverage (nextest + llvm-cov) is now measured on the
  checked features instead of `--all-features` (`io.rs` went from a biased
  0 % to ~82 % line coverage).
- *(petgraph-compat)* **Deterministic iterator order** — all iterators
  exposed on `&Graph` (`node_identifiers`, `node_references`,
  `edge_references`, `neighbors`, `neighbors_directed`, `edges`,
  `edges_directed`) now yield items in a canonical sorted order (ascending
  node id, lexicographic `(source, target)`, ascending child/parent/target/
  source depending on the iterator) instead of raw `HashMap`/insertion
  order. This fixes an intermittently empty `greedy_matching` result
  reproduced on v0.17.0 (iteration order visiting sinks first). **Behavior
  change**: code relying on a specific iteration order must not rely on it
  anymore — the order is now specified and tested. Directed algorithm
  results (toposort, SCC, dominators, shortest paths) are unchanged.
- *(petgraph-compat)* **Doc scope tightened** — algorithms with undirected
  semantics (`bridges`, `greedy_matching`, `maximum_matching`,
  `is_bipartite_undirected`, `is_cyclic_undirected`, `dsatur_coloring`,
  `min_spanning_tree*`, `articulation_points`) are removed from the
  « verified working » table of `docs/petgraph-compat.md` (and `.fr.md`):
  `IntoNeighbors` yields outgoing neighbors only, so they do not see a true
  undirected projection on `&Graph`. They remain unsupported on direct
  `&Graph`; the new `Graph::try_undirected()` view above is their verified
  entry point.

- *(model)* **BREAKING — fail-closed closure** (P0 plan, MR 2
  `agent/fix-p0-closure-integrity`): `Graph::rebuild_closure()` is replaced
  by `Graph::try_rebuild_closure() -> Result<(), ValidationError>` (requires
  `C: GlobalConstraints`): the graph is validated first and the closure is
  marked fresh only after a complete success — an incoherent graph never gets
  a fresh (or partial) closure. **`add_node` and `get_mut` now invalidate the
  incremental closure** (conservatively, even for payload-only `get_mut`
  mutations): a fresh closure can no longer stay authoritative on a
  desynchronized graph — this fixes the reproduced P0 defect where `link()`
  accepted a cycle after a `get_mut` bypass (and the symmetric over-refusal
  after an `add_node` replacement). Queries fall back to on-the-fly BFS
  reachability while the closure is stale. `GraphBuilder::build_with_closure`
  migrates to the fail-closed rebuild (no double validation). Security docs
  updated: `validate_global` + `try_rebuild_closure` replace the
  `check_invariants`-alone recommendation, and the blanket « no panic » claim
  is nuanced (audited paths only; `get_mut` remains a documented low-level
  bypass, P1). **Migration**: replace `g.rebuild_closure()` with
  `g.try_rebuild_closure()?` (or `.unwrap()`/`.expect()` in tests and
  benches). *SemVer note: verification deferred to release time (maintainer
  decision 2026-12-27 — no release planned until an external user appears);
  the CI semver step runs with `continue-on-error` until then.*
- *(date)* **BREAKING — fail-closed timestamp helpers** (P0 plan, MR 3
  `agent/fix-p0-date-rng`): `ts_to_local(ts)` now returns
  `Result<OffsetDateTime, DateError>` and `format_ts_local(ts)` returns
  `Result<String, DateError>` (feature `dates`). An out-of-range timestamp
  (e.g. `i64::MIN`/`i64::MAX`) is refused with the new
  `DateError::InvalidTimestamp { timestamp, source }` instead of silently
  falling back to the current time, and a formatting failure returns
  `DateError::Format { source }` instead of an empty string. `DateError`
  is `#[non_exhaustive]` and exposes the underlying `time` errors through
  `source()`. **Migration**: handle the `Result` (`?` in fallible
  contexts, `.unwrap()`/`.expect()` in tests and demos). `format_date`,
  `local_offset`, `today` and `day_bounds` are unchanged; their UTC
  fallbacks are audited and tracked as P1 debt. *SemVer note: same
  deferral as MR 2 (maintainer decision 2026-12-27) — verification at
  release time; next release from master = 0.18.0.*
- *(api)* **BREAKING — `#[non_exhaustive]` API contract markers** (P1 plan,
  MR P1-1 `agent/chore-p1-non-exhaustive`): `BuildOp`, `ConstraintClass`,
  `AutoImport`, `RoutedImport` and `ModularityError` are now
  `#[non_exhaustive]` — the last public enums without the marker (audit: all
  other public enums already carried it). Downstream code matching on these
  enums exhaustively must add a wildcard arm; variant construction is
  unchanged. `DateError` is also re-exported at the crate root
  (`mirt_core::DateError`, feature `dates`), uniformly with the other error
  types. One in-repo test match migrated (wildcard arm in `tests/model.rs`).
  *SemVer note: same deferral as MR 2/MR 3 — verification at release time;
  rides the open 0.18.0 train (no release planned before an external user
  appears).*
- *(date)* **BREAKING — UTC fallbacks made fail-closed** (P1 plan, MR P1-2
  `agent/fix-p1-date-fallbacks`): `local_offset()`, `today()`,
  `day_bounds()` and `format_date()` now return `Result<_, DateError>`
  (feature `dates`), joining `ts_to_local`/`format_ts_local` (MR 3). New
  variant `DateError::LocalOffsetUnavailable { source }` reports hosts
  where the OS cannot provide the local UTC offset, instead of silently
  falling back to UTC; `format_date` reports `DateError::Format` instead of
  an empty string. `Node::is_completed_on_date` returns
  `Result<bool, DateError>` (unparseable date strings still yield
  `Ok(false)`, unchanged) and `model::today()` returns
  `Result<String, DateError>`. `now_timestamp()` stays infallible (UTC).
  The defect was latent (only triggered on hosts without local-offset
  information); Ok-path characterization tests in
  `tests/p1_date_fallbacks.rs`. *SemVer note: same deferral — rides the open
  0.18.0 train.*
- *(model)* **BREAKING — `Node` adjacency fields are private** (P1 chantier
  A1, `agent/refactor-p1a-node-hardening`, plan note 116): `Node.parents`
  and `Node.children` are no longer public fields — read them with the new
  `parents()` / `children()` getters *(removed by chantier A2 below: adjacency
  moved into `Graph::adj`, read via `Graph::parents(id)`/`Graph::children(id)`)*; structural writes go through the
  validated link operations (or the `NodeData` trait mutators, which remain
  the documented low-level bypass until chantier A2 moves adjacency into
  `Graph`). Struct literals `Node { .. }` outside the crate no longer
  compile: use `Node::new` plus the public domain fields (`name`, `alias`,
  `created`, `completed`, `id`). `get_mut` is doc-deprecated (removal or
  restriction announced at chantier A2) and `add_node` remains the
  documented low-level path, now pointing at `try_add_node` for validated
  insertion. In-repo call sites migrated (tests, examples, benches —
  mechanical getter / trait-mutator rewrites, semantics preserved).
- *(ci)* **GitHub Actions pinned by commit SHA (supply-chain, C1)** — all
  `uses:` in `.github/workflows/` (ci, release-dry-run, binder-base;
  tooling was already pinned) now reference a full commit SHA with the
  version in a comment, and `binder/Dockerfile.base` pins
  `rust:slim-bookworm` by multi-arch digest. Tags and branches no longer
  float: updating an action is a deliberate SHA bump (policy documented in
  the ci.yml header).
- *(ci)* **Job-level path-filtering + concurrency (MR-7b)** — on pull
  requests, the four CI jobs only run when build-relevant files changed
  (new `changes` job with `dorny/paths-filter` pinned by SHA); pushes to
  master always run the full matrix, and a failing filter still runs the
  jobs (fail-closed). Filtering is job-level `if:` only — never
  workflow-level `paths-ignore` while the four checks are required by the
  « Main Protected » ruleset (a skipped job reports a « skipped » check,
  which counts as green). `concurrency` cancel-in-progress on pull
  requests in ci + tooling.
- *(ci)* **Dependabot for GitHub Actions** — `.github/dependabot.yml`
  (weekly, Monday 09:00 Europe/Paris) opens automated PRs bumping the
  SHA-pinned actions, so the C1 pins no longer freeze versions.
- *(refactor)* **MR-6a: mutualized BFS loops (note 119, G2)** — new private
  module `src/traversal.rs` with two `pub(crate)` helpers:
  `bfs_reachable_set` (replaces the identical inline collect loops of
  `descendant_ids`, `ancestor_ids` and `try_rebuild_closure`) and
  `bfs_distances` (replaces the identical distance loops of
  `ancestor_distances` and the naive test references in `centrality.rs`).
  No behavior change: same dangling-id contract, same outputs; loops with
  distinct semantics (`reachable` early-exit hot path,
  `lowest_common_ancestor`, Brandes `accumulate_from`, ordered multi-start
  `compact_ids`, 3-color DFS) intentionally kept inline with explanatory
  comments. 3 new tests incl. the dangling-id contract.
- *(docs)* **Release process aligned with practice (git-cliff)** — the
  curated `[Unreleased]` section is retitled to `[X.Y.Z] — date` at release
  (fresh skeleton inserted above for the next cycle) and mirrored manually
  in CHANGELOG.fr.md; `git cliff --unreleased` is the cross-check preview.
  RELEASING.md and the cliff.toml header comment now say so explicitly:
  `git cliff --prepend` must NOT be used while a curated `[Unreleased]`
  exists (the generated section would land above it, leaving a zombie
  section — demonstrated 2026-12-29 on a /tmp copy).
- *(refactor)* **MR-6b: mutualized Kahn constructions (note 119, G1)** —
  `src/traversal.rs` gains `indeg_map` (replaces the in-degree construction
  duplicated verbatim in `topological_order`, `depth`,
  `topological_generations` and `lexicographical_topological_sort`) and
  `depth_map` (replaces the Kahn longest-path loop duplicated verbatim in
  `depth` and `topological_generations`). No behavior change: same
  iteration order (`nodes().keys()`), same outputs; variants with distinct
  semantics (`all_topological_sorts` existing-parents-only indegree,
  `backprop` reverse Kahn) kept inline with comments. 2 new tests.
  Observation flagged for a separate arbitration: `topological_order`
  breaks ties by *descending* id (ascending sort + `pop()` from the end),
  while its doc says "ascending id" — pre-existing, not changed here.
- *(ci)* **Supply-chain hardening (P0, triage lot 20 agents 2026-12-29)** —
  `id-token: write` is no longer granted at **workflow** level in
  `.github/workflows/ci.yml`: it is scoped to the single `quality` job that
  needs it (tokenless Codecov upload via codecov-action v7), so PR code
  running in any other job no longer receives an OIDC token. Workflow-level
  permissions are now read-only (`contents: read`, `pull-requests: read`).
- *(binder)* The Binder base image is now pinned **by digest**
  (`ghcr.io/ciriol/mirt-binder-base:latest@sha256:571a0c97c1086fc476a3f6aa9432112d1d8017a8dfe4ee9df8203abbc84e0b88`,
  P0 triage lot 20 agents 2026-12-29) instead of the mutable `:latest` tag
  alone; the Dockerfile comment documents how to refresh the digest.
- *(docs)* `AGENTS.md` now documents the deliberate exception to "everything
  must pass": `cargo semver-checks check-release` is deferred to release time
  (runs in CI with `continue-on-error: true`, maintainer decision
  2026-12-27, intentional pre-1.0 breaking changes). This resolves the
  drift between AGENTS.md and `.github/workflows/ci.yml` flagged by the
  lot 20 audit (P0) without changing CI behavior.
- *(internal, P6 dedup — lot 20 audit-generalization, MAJEUR constat 15)* —
  **Duplicated algorithm cores mutualized, behavior unchanged (no public
  API change)** —
  - `src/shortest_path.rs`: the three DAG longest-path variants
    (`dag_longest_path`, `dag_longest_path_length`,
    `dag_longest_path_weighted`) share the private helpers `dag_relax`
    (relaxation over `topological_order`, edge cost as `Option<f64>` so
    non-finite costs / dangling ids / missing weights are skipped
    fail-closed), `dag_longest_end` (deterministic end selection: ascending
    id, `total_cmp`, smallest id wins ties) and `dag_reconstruct` (bounded
    predecessor walk); the Dijkstra/A* heap loop is shared via
    `best_first_search` with a `priority(node, dist)` closure.
  - `src/traversal.rs`: new private cores `kahn_order<K: Ord>` (Kahn +
    min-heap skeleton shared by `topological_order` and
    `lexicographical_topological_sort`) and `dfs3` (generic iterative
    3-color DFS with `on_back_edge` / `on_black_revisit` / `on_finish`
    callbacks, shared by `find_cycle`, `find_diamond` and the post-order DFS
    of `dominators::immediate_dominators`).
  - `src/model.rs`: the diamond rule is extracted into the named helper
    `disjoint_ancestors_diamond`, shared by `classify_structure` and
    `link_creates_diamond`.
  - Contracts pinned by unit characterization tests (`p6_pin_*` in
    `src/model.rs` and `src/traversal.rs`); all 364 tests pass unchanged.
- *(model)* **BREAKING (pre-1.0, maintainer-arbitrated 2026-12-29, sole-user
  library): `is_date_name` now recognizes all date scales** — bare years
  (`2026`), ISO weeks (`2026-W03`), instants (`2026-01-15T14:30[:45[.123]]`)
  and deep time (`65 Ma`, `12000 BP`, `12 ka`) in addition to strict
  `YYYY-MM-DD`. Consequently `Node::is_date_node`, `validate_node_name`
  (date-format names are reserved) and `validate_date_node_name` accept these
  shapes: a node named « 2026 » is now a date node and `DateRooted` rejects
  links to it. Still implemented without the `time` crate (feature-parity
  invariant); ISO week-53 existence is hand-rolled (Sakamoto's algorithm).
  GEDCOM-modified names (`ABT 1900`) are not recognized (scale shapes only).
  Known boundary difference: `9999-W52` is accepted as a shape but
  `date::scale::Stamp::parse` refuses it (Sunday in year 10000, outside
  `time::Date`'s range). Depends on `date::scale` (MR #136).

### Fixed
- *(perf)* **Chantier A3 lot 1 — validation paths recover the A2 adjacency
  indirection cost** (note vault 126, maintainer arbitration 2026-12-30
  « cache local des slices », no breaking): `check_invariants`, the shared
  `dfs3` closures of `find_cycle`/`find_diamond`, `validate_coherence` and
  the `try_undirected` link collection now bind/iterate `Graph::adj` entries
  directly (dense invariant: adj keys == node ids) instead of paying one
  `HashMap::get` per node/visit through `children()`/`parents()`. Internal
  change only — new `pub(crate)` read-only `adj_entries()` accessor, no
  public API change. Bench A/B vs master HEAD `6234e5e` in **alternating
  protocol** (A/B/A/B same session, 3 rounds × 2 trees, protocol of lot
  `a2-perf-avant`): `check_invariants (n=1000)` **−18 to −23 %** (constant
  across all 3 rounds; HEAD 2148/2224/2251 µs vs fixed 1754/1758/1737 µs),
  `try_undirected validation` **−13 to −15 %** (constant across 3 rounds and
  3 sizes n=100/1000/5000). Controls neutral (`validate_new_link` +0.6 %).
  Note (vault 126, suite 18.15): single-pass cross-time comparisons are
  unreliable for long benches — all perf claims now use the alternating
  protocol; the A3-2 algo debts (transitive_reduction, canonical_hash) did
  **not** reproduce under it and were closed without code change.
- *(io)* **Fail-closed hardening of the readers in `src/io.rs` (review-io
  report, 4 MAJOR findings)** — no more silent data loss on hostile input:
  - node-link JSON ids that do not fit in `Ix` are rejected with the new
    `NodeLinkError::IdOutOfRange { file_id }` variant (both enums are
    `#[non_exhaustive]`, so this is a backward-compatible minor addition)
    instead of being silently imported under a saturated `from_usize` id —
    checked on node ids and link endpoints, in `from_node_link_json` and on
    the classification paths of `auto_from_node_link_json` /
    `routed_from_node_link_json` (petgraph branch included);
  - GraphML documents declaring more nodes than `Ix` can represent are
    rejected with the new `GraphMlError::IdSpaceExhausted { declared }`
    variant instead of silently replacing nodes once the sequential id
    space saturates (`add_node` replaces) — checked in `from_graphml` and
    on the classification/petgraph paths of `auto_from_graphml` /
    `routed_from_graphml`;
  - a nested `<node>` is rejected with `GraphMlError::Xml` instead of
    silently losing the outer node;
  - `edgedefault` is now checked on both `<graph>` and `<graph/>` forms,
    whitespace-trimmed, and any value other than `"directed"` is rejected
    (`undirected` in any case with `GraphMlError::UndirectedGraph`, other
    values with `GraphMlError::Xml`) instead of silently importing a
    non-directed document as directed.
  8 new integration tests (`tests/io.rs`, `tests/graphml.rs`); criterion
  group `serialization` shows no regression on the readers.
- *(entropy)* **`random_walk_entropy_rate` — two wrong-result fixes** (review
  lot 20, P2 findings on `src/entropy.rs`): (1) the power iteration did not
  converge on periodic chains (period 2), so the rate oscillated with the
  parity of `iterations` (bowtie graph: 0.333/0.667 instead of the stationary
  0.5 bit) — π is now computed on the *lazy* chain `π ← 0.15·π + 0.85·π·P`,
  which is aperiodic and shares the stationary distributions of `P` while the
  rate is still evaluated on the original `P`; (2) a dangling child id
  (low-level `get_mut` + `add_child` bypass) made the transition row
  sub-stochastic, π lost mass at every round and the rate collapsed to 0.0 —
  the dangling link is now ignored and the row renormalized over the existing
  children (symmetric with `in_degree_entropy`'s dangling parents), with a
  self-loop fallback when a node has no existing child. Rustdoc contract
  updated (lazy iteration, dangling semantics, complexity). New regression
  tests in `src/entropy.rs`: bowtie converges to 0.5 bit for any parity of
  `iterations`, bowtie + dangling child stays 0.5 bit, all-children-dangling
  self-loop. Behavior on coherent graphs (empty/singleton/star/path) is
  unchanged (≈ 0). No API change.
- *(model)* **panic in the Dilworth path (`max_antichain` / `min_chain_cover`)
  on incoherent graphs fixed** (lot 20 review, P3 finding 1, proven by a
  failing probe before the fix): `dilworth_matching` indexed `pos[&d]` on
  every descendant id, but `descendant_ids` includes dangling ids (contract
  of `bfs_reachable_set`) while `pos` only holds real node ids — reachable
  from the public API via the documented `get_mut().add_child(99)` bypass
  or unvalidated deserialization (`no entry found for key` panic at
  `src/model.rs`). Descendant ids are now resolved with
  `filter_map(pos.get)`, so dangling ids are ignored like everywhere else:
  no panic, and the result equals the one on the coherent subgraph.
  Regression probes `probe_dilworth_dangling_descendant_never_panics` /
  `probe_dilworth_coherent_graph_preserved` (`tests/p0_algo_panics.rs`) and
  `max_antichain_ignores_dangling_descendants` (`tests/model.rs`); rustdoc
  of `dilworth_matching`, `max_antichain` and `min_chain_cover` updated.
- *(builder)* **`GraphBuilder::add_node` rejection is now atomic** (lot 20
  review, P3 finding 2, proven by a failing test before the fix): the id
  was inserted into `seen_ids` **before** `check_fresh_payload` and not
  removed on the error path, so after a rejected payload the builder wrongly
  refused any later declaration of the same id (`DuplicateNodeId` on an id
  never journaled). The payload is now validated first, preserving the
  invariant « `seen_ids` mirrors the journaled `AddNode` ops » on error
  paths; duplicate detection stays fail-fast. Regression test
  `add_node_rejected_payload_does_not_consume_the_id` (`tests/builder.rs`);
  rustdoc of `add_node` updated.
- *(centrality, community)* **bit-reproducible `harmonic_centrality` and
  deterministic `UnknownNodes` witness** (batch P5, review 2026-12-29 — two
  MAJOR findings): two results still depended on the randomized HashMap
  iteration order. `harmonic_centrality` summed the `1/d` terms while
  iterating the `HashMap` returned by `ancestor_distances` — float addition
  is not associative, so the rounding varied bit-for-bit from call to call
  within the same process (505 distinct bit-snapshots over 20 000 calls on
  the repro fixture pre-fix); the sum is now accumulated in ascending
  node-id order (`all_ids()` is sorted), documented in the rustdoc.
  `ModularityError::UnknownNodes` collected its `Vec` while iterating the
  caller's `HashMap` partition — the witness order varied across processes
  (40 distinct orders over 40 runs pre-fix); it is now sorted ascending
  (`sort_unstable()`, `Ix: IndexType: Ord`) and the variant doc states the
  guarantee. No behavior change on coherent graphs beyond the now
  deterministic rounding / witness order. Probes: `tests/p0_determinism.rs`
  — `probe_d4_harmonic_centrality_bit_reproducible` (20 000 calls) and
  `probe_d5_unknown_nodes_witness_sorted_deterministic` (8 unknown ids,
  40 runs) fail on the unfixed code and pass after the fix; bench
  `harmonic_centrality (n=1000 multitree)` added in `benches/bench.rs`
  (baseline `fix-cc-p5-base`, no regression > 5 %).
- *(model)* **`topological_order` tie-break aligned with the documented
  contract + worst-case complexity fixed** (batch perf pipeline, note 119):
  the Kahn frontier was re-sorted with `sort_unstable()` at every iteration
  and emitted with `pop()` (largest id first) — ties were broken by
  **descending** id although the rustdoc promised « ties broken by ascending
  id », and the per-iteration re-sort made wide graphs O(V² log V) instead
  of the documented O(V + E). The frontier is now a `BinaryHeap<Reverse<Ix>>`
  min-heap: ties broken by ascending id (as documented) and O((V + E) log V);
  the rustdoc complexity mention was updated accordingly. Measured with the
  new reference bench (release, reps=5): antichain n=4000 4.38 ms → 0.84 ms
  (×5.2, scaling back to linear), chain unchanged (order checksum
  bit-identical), `valid=true` everywhere. New regression test
  `topological_order_ties_broken_by_ascending_id` (roots {1,2} + child 3 →
  `[1, 2, 3]`, compared without prior sorting).
- *(model)* **fresh-id collision in `meld` / `duplicate_subtree` — silent
  node loss fixed** (backlog note 119, finding F8, proven by phase-0
  probes): fresh ids were computed through `to_usize`/`from_usize` —
  `to_usize` **wraps** negative ids (`-1i64 as usize` = `usize::MAX`) and
  `from_usize` **saturates** at the type's max, so (a) with any negative id
  present, every fresh id collapsed to the same `Ix::MAX` value, and (b)
  with `max_id == Ix::MAX` (even with strictly positive ids), `max + 1`
  saturated back onto the existing max id. The raw node insertion being an
  unconditional `HashMap::insert`, a colliding fresh id **silently replaced
  the existing node**: data loss with `Ok(())` returned (payloads
  overwritten, nodes dropped), `SelfLoop` when a remapped link fell onto
  itself, or an « add with overflow » panic in debug for
  `duplicate_subtree`. Fresh ids are now allocated in the **Ix space**
  (max over `Ix: Ord`, then ascending successors), strictly above every id
  present — the documented « max id + 1, … » contract and the D2
  ascending-order assignment are unchanged for all previously-working
  inputs. When no id above the maximum exists (`max == Ix::MAX`) or can be
  computed (max ≥ 0 not representable as `usize`, exotic 32-bit targets),
  the operation fails closed with the new `LinkError::IdSpaceExhausted {
  max_id }` variant (additive on the `#[non_exhaustive]` enum) and the
  graph is left unchanged. Phase-0 probes: `tests/p0_meld_fresh_ids.rs` —
  7/7 failed on the unfixed code (4× silent `Ok` with node/payload loss,
  1× debug overflow panic, 2× `SelfLoop`), 8/8 green after the fix (incl.
  1 preservation probe passing before and after). `duplicate_subtree` had
  the same defect class and is fixed in the same MR (scope extension, as
  `random_dag` was in MR-3).
- *(shortest_path, model, community)* **deterministic witnesses and sums**
  (backlog note 119, findings D1+D2+D3): three results depended on the
  randomized HashMap iteration order. `dag_longest_path` /
  `dag_longest_path_weighted` picked the endpoint with
  `dist.iter().max_by(total_cmp)` — on a cost tie the witness path varied
  across processes; they now iterate candidates in ascending id order and the
  **smallest id wins a tie** (documented contract), with `total_cmp` keeping
  NaN costs deterministic. `dag_longest_path_length` folded the max with
  `>=`, which is order-dependent as soon as a NaN cost appears — now
  `total_cmp`. `meld` assigned fresh ids to conflicting nodes while iterating
  `other.nodes()` — the id↔node assignment varied across processes; nodes are
  now processed in ascending original-id order (documented). `modularity`
  accumulated the float sum in the HashMap order of communities — float
  addition is not associative, so the rounding varied (4 distinct roundings
  observed over 40 runs pre-fix); the sum is now accumulated in ascending
  community id order (documented). Phase-0 probes:
  `tests/p0_determinism.rs` — 5/5 non-determinism probes failed on the
  unfixed code (2 distinct path witnesses over 30 runs, 2 distinct NaN
  outcomes, 2 distinct fresh-id assignments, 4 distinct modularity roundings
  over 40 runs), 8/8 green and stable after the fix; 3 preservation probes
  (unique max, conflict-free meld, trivial modularity) pass before and after.
  Note: while reading `meld`, a related id-representability issue was
  observed in the `next_fresh` computation (`to_usize` wraps on negative ids
  — F5 class); recorded as candidate finding F8 in note 119, out of this
  MR's scope.
- *(lint, model, sort)* **`expect_used = "deny"` — no `expect()` outside dev
  code** (backlog note 119, finding F7 — the lint gap left by
  `unwrap_used = "deny"`): `[lints.clippy]` now denies `clippy::expect_used`
  crate-wide. The 4 production `expect()` sites are converted to panic-free
  equivalents with their invariants documented — **no behavior change on any
  reachable input**: `Graph::link_weighted` expected `origin`/`dest` to be in
  the node map on `get_mut` calls whose existence is already guaranteed by
  the `NodeNotFound` check at the top of the function (always performed, even
  with `unchecked`) — now `let-else` returns of that same error as
  unreachable defense-in-depth; `natural_cmp` (sort) expected a first char on
  `split_chunks` output, which never emits empty chunks (transitions at
  strictly increasing char indices + `start < s.len()` guard) — now
  `is_some_and`, with new unit tests pinning both the ordering semantics and
  the never-empty-chunk invariant (also closes the « sort.rs has no unit
  tests » gap, C3, for this module). Dev code (test modules, `tests/`,
  benches, examples) carries explicit `allow(clippy::expect_used)`, mirroring
  the `unwrap_used` pattern. Phase-0 record: with `-W clippy::expect_used`
  the unfixed code fired **140 times** (4 in production `src/`, the rest in
  dev code); after the fix, clippy ×3 configs is clean with the lint denied,
  and a positive control (temporarily removing one test file's allow) makes
  clippy fail on that file's `expect` — the lint genuinely bites.
- *(random)* **fail-closed random generation** (backlog note 119, finding
  F6, proof captured by the batch review lot 1): generated ids are `1..=n`
  built with the **saturating** `Ix::from_usize`, so an `n` beyond the id
  space of `Ix` silently collapsed distinct nodes onto the max id
  (`add_node` replaces duplicates) while the O(n²) generation loop
  effectively hung — observed at 97.6 % CPU for ≥ 8 min on
  `random_multitree::<u16>(70_000, 0.5, 42)`. Invalid `p` was silently
  accepted too (NaN → edgeless graph, `p <= 0` → no links, `p >= 1` → every
  pair attempted). New fail-closed API: `try_random_multitree` /
  `try_random_dag` validate `n` against the id space of `Ix` and `p`
  against a finite value strictly inside ]0, 1[ **before** generating
  anything, returning the new `RandomGenError`
  (`NodeCountExceedsIndexSpace { n, max_id }` /
  `InvalidProbability { p }`). **Behavior change**: the infallible
  `random_multitree` / `random_dag` wrappers (signatures unchanged) now
  panic with a readable message on invalid parameters instead of hanging or
  returning wrong graphs — use the `try_` variants to handle the error.
  `random_dag` shared the exact same bug class (same saturating
  `from_usize`, same O(n²) loop) and is fixed in the same MR. Generation
  stays O(n²): intended for tests, fuzzing and demos, keep `n` modest.
  Phase-0 probes: `tests/p0_random_failclosed.rs` — 4/5 probes failed on
  the unfixed code (2 watchdog-detected hangs on `random_multitree` and
  `random_dag` in `u16` n=70 000, 2 silent acceptances with the full
  `(p, edges)` witness lists incl. NaN → 0 edges), 8/8 green after the fix.
- *(petgraph-compat, conversion, index)* **fail-closed node ids** (backlog
  note 119, finding F5, design arbitrated « validator + fail-fast »): a
  negative signed node id *wrapped* when widened (`-5i64 as usize` is huge),
  so `NodeIndexable::node_bound()` returned a huge bound and `to_index()` a
  huge index — node-indexed petgraph algorithms (`tarjan_scc`,
  `is_cyclic_undirected`, `bellman_ford`, `spfa`, `johnson`,
  `min_spanning_tree`, matchings, …) panicked deep inside petgraph with an
  opaque allocation/bounds error, reachable via the public API
  (`add_node(Node::new(-5, …))` then `petgraph::algo::tarjan_scc(&g)`). The
  `NodeIndexable` impl now **fails fast with a readable message** on
  unrepresentable ids (the trait has no error channel: documented contract
  violation, not a recoverable error), and `node_bound` panics readably when
  `max_id + 1` overflows `usize`. New public API to handle the violation
  without panicking: `Graph::check_petgraph_node_ids()` +
  `PetgraphNodeIdError` (feature `petgraph-compat`, deterministic witness:
  first offending id in ascending order) and the provided predicate
  `IndexType::is_representable_as_index()` (usize round-trip:
  `from_usize(to_usize(self)) == self`; negative ids wrap, oversized ids
  truncate). **Behavior change**: `from_petgraph` / `project_petgraph` now
  reject payload ids not representable as petgraph node indices (new
  `ConversionError::PetgraphNodeId`) — every graph produced by the
  conversion path satisfies the node-index contract; only kept nodes are
  checked in projections. `to_petgraph` is unchanged (dense petgraph
  indices, mirt ids only in payloads/`IdMap`: immune by construction, now
  documented). Algorithms that never call `node_bound`/`to_index`
  (`kosaraju_scc`, `toposort`, `dijkstra`, `has_path_connecting`, …) keep
  working on any ids. Phase-0 probes: `tests/p0_petgraph_node_ids.rs` —
  3 probes failed on the unfixed code (opaque « capacity overflow » inside
  petgraph's allocator; `node_bound()` silently returned
  18446744073709551612), 10/10 green after the fix.
- *(entropy, shortest_path)* **fail-closed algos** (backlog note 119, findings
  F3+F4, MR-2, found by the batch review lot 1): `Graph::in_degree_entropy`
  no longer underflows `usize` (panic in debug / wrong result in release)
  when dangling parent ids — constructible via the public `NodeData::add_parent`
  mutators + `Graph::get_mut` — inflate the in-degree map beyond the node
  count; dangling parents are now ignored (they are not nodes), which also
  keeps the histogram semantically correct. `ShortestPaths::path_to` no longer
  loops forever on a cyclic `pred` map (public fields): the walk is bounded by
  `dist.len()` steps and returns `None` on a detected cycle. Phase-0 probes:
  `tests/p0_algo_panics.rs` — F3 panicked at `src/entropy.rs:63` and F4 hung
  (5 s watchdog) on the unfixed code; 4/4 green after the fix.
- *(date)* **fail-closed panics** (backlog note 119, findings F1+F2, found by
  the batch review lot 1): `ts_to_local` / `format_ts_local` no longer panic
  when the local date-time overflows once the UTC offset is applied (e.g.
  9999-12-31 23:59:59 UTC with a positive offset → local year 10000) — new
  additive variant `DateError::LocalDateTimeOutOfRange` (`checked_to_offset`
  instead of panicking `to_offset`); `day_bounds` no longer panics on extreme
  `date` / `offset_hours` (duration-construction or addition overflow) — new
  additive variant `DateError::DayBoundsOutOfRange` (checked arithmetic),
  propagated by `Node::is_completed_on_date`. Phase-0 probes:
  `tests/p0_date_panics.rs` — 3 probes failed with real panics on the
  unfixed code (`src/date.rs:99` / `:125`), 5/5 green after the fix.
- *(validation)* **P0 — bidirectional weight validation** (corrective plan
  « P0 », MR 1 `agent/fix-p0-weight-integrity`): `validate_global` /
  `validate_coherence` now check weights in **both** directions. New
  `ValidationError::MissingWeight { from, to }` — a link present in the
  adjacency lists with no entry in the weight table — reported after the
  existing orphan-weight check, with a deterministic witness (edges sorted,
  O(E log E), no allocation from `max_id`). **Behavior change**: graphs
  built through the documented `get_mut` bypass or raw deserialization with
  links but no weight entries are now **refused** (previously accepted).
  Note that JSON cannot carry weights at all (tuple-keyed maps are not
  JSON-deserializable), so raw `serde_json` imports with links must re-apply
  them through `link_weighted` — a validated `Deserialize` remains P1 debt.
  Public error contracts preserved by explicit mapping:
  `ConversionError::MissingWeight` (`to_petgraph`) and
  `UndirectedError::MissingWeight` (`try_undirected` /
  `try_undirected_compacted`, whose now-redundant second pass was removed).
- *(model)* **`meld` / `duplicate_subtree` preserve edge weights** — links
  are collected sorted with their cloned weights **before** the transaction
  and re-applied via `link_weighted` (previously `tx.link` replaced every
  weight with `E::default()`: a weight of 42 came out as 0). A weightless
  link of the source graph is refused with the new
  `LinkError::MissingWeight { origin, destination }` (witness in the source
  id space, deterministic); the operation stays atomic (original strictly
  unchanged on error). `duplicate_subtree` reads adjacency and weights from
  the original graph rather than the induced subgraph, and only the **new
  graft edge** carries `E::default()` (documented). `duplicate_subtree`
  with an unknown source returns `LinkError::NodeNotFound` instead of
  panicking on an empty id map.
- *(model)* **`unlink` never panics** — unknown endpoints return
  `LinkError::NodeNotFound`, an absent link `LinkError::NotFound`; the
  `.expect("origin/dest in graph")` calls that panicked on incoherent
  graphs (e.g. a dangling adjacency created through `get_mut`) are gone.
  Weight removal and closure invalidation on the normal path are preserved.
- *(builder/transaction/io)* **Insertion payload contract** — new
  `ValidationError::UnexpectedAdjacency { id }`: a payload presented for
  insertion must report its own id and carry **no** pre-filled adjacency
  (adjacency is built through the validated link operations only).
  Enforced by `GraphBuilder::add_node` (`BuildError::Validation` with the
  operation index), `GraphTransaction::add_node` (new
  `TxError::InvalidNode`), `from_node_link_json` (new
  `NodeLinkError::InvalidPayload`) and `from_graphml` (new
  `GraphMlError::InvalidPayload`). No new `C: GlobalConstraints` bound on
  the readers; `Graph::add_node` remains a documented low-level path (P1
  debt).
- *(model)* **Bounded sweep of neighbouring transformations** — `union`,
  `intersection`, `difference` and `contract_nodes` now enumerate links
  from adjacency (the link source of truth) and refuse a weightless link
  with `LinkError::MissingWeight` through their existing `InvalidLink`
  wrappers, instead of silently dropping it or inventing `E::default()`;
  edges are sorted before any check so the first error is deterministic.
  `filter` and `transitive_reduction` keep their infallible signatures:
  their defaulting behaviour on incoherent input is now documented in their
  rustdoc and tracked as P1 (fallible variants).
- *(tests)* **Fixture migration + P0 regression suite** — the
  cycle/diamond/domain-rule/deep-chain tests that built weightless links
  through the `get_mut` bypass moved to `src/validation.rs`, where the
  crate-private `apply_link_raw` builds *weighted* incoherent graphs (the
  public API cannot: `link_weighted` validates, the bypass creates
  weightless links, JSON cannot carry weights). The deep JSON import test
  now asserts the fail-closed `MissingWeight` refusal. New suite
  `tests/p0_weight_integrity.rs` (21 tests): the six review probes with
  exact error-variant assertions, atomicity on error, `Clone` non-`Copy`
  weights, deterministic witnesses and bounded-sweep characterization.
- *(random)* **P0 — PRNG seed collisions removed** (MR 3
  `agent/fix-p0-date-rng`): the internal xorshift64* generator remapped
  seeds with `seed | 1`, so every even/odd pair collided — seeds 42 and 43
  produced identical sequences and identical random DAGs. `Rng::new` now
  maps distinct nonzero seeds to distinct states; `0` remains aliased to
  `1` by design (xorshift fixed point at 0 — an alias-free mapping of all
  `u64` values onto nonzero states is impossible without a fallible API,
  tracked as P1 debt). **Behavior change**: the sequences of **even**
  seeds change versus the historical mapping — benchmark inputs generated
  with seed 42 (`benches/bench.rs`) and any sequence-dependent
  expectations must be regenerated. The same remapping was fixed in the
  `cidr` demo example's local PRNG copy (`examples/demos/cidr.rs`).
  Regression probes: `tests/p0_date_rng.rs` (distinct even/odd pairs,
  same-seed determinism, zero-alias contract, boundary-seed validity)
  plus unit tests on the generator states in `src/random.rs`.
- *(shortest-path)* **Two wrong-result fixes in `src/shortest_path.rs` (review
  2026-12-29, lot 20, constats P2)**, each reproduced by a failing test before
  the fix and pinned green after (`tests/shortest_path.rs`, new file):
  - **P2-1 — `astar` could return a suboptimal path with an admissible
    heuristic that is negative away from the goal.** The heap key was
    `Reverse(cost.to_bits())`, which reverses the order on negative `f64`, so
    entries with `f = g + h < 0` were popped after larger positive `f`
    (repro: `dist[goal] = 10.0` instead of `2.0`). `key()` now maps `f64` to
    `u64` monotonically over the whole range (same mapping as
    `f64::total_cmp`), so optimality holds for every admissible `h`, negative
    included. No API change; rustdoc updated.
  - **P2-2 — the `dag_longest_path*` family relaxed non-finite costs.** Unlike
    `dijkstra`/`astar` (which skip them), the three DAG variants accepted any
    cost: a missing weight rendered `+inf` by the documented closure produced
    an infinite « longest path » (`Some((path, inf))`), and `NaN` won the
    maximum. All three variants now skip non-finite costs (NaN included) —
    fail-closed, consistent with `dijkstra`/`astar` and with
    `dag_longest_path_weighted` on a weightless link. Probe D1c
    (`tests/p0_determinism.rs`) updated to pin the new deterministic result
    (`Some(0.0)` instead of `Some(NaN)`).
  Perf impact measured with the new criterion group `algos`
  (`benches/bench.rs`, n=1000 seed 42, alternating pre/post rounds pinned to
  one core): no regression beyond noise — dijkstra/astar ≈ 0 %,
  `dag_longest_path` between -5.6 % and +4.5 % depending on the round, within
  the < 5 % criterion.
- *(constraints)* **Self-loop guard in `Constraints::check_link` (C5, note
  vault 125 — maintainer design arbitration 2026-12-29)** — a direct trait
  call `check_link(g, a, a)` used to return `Ok(())` (`reaches(a, a)` is
  false), contradicting the documented « no self-loops » contract, even
  though the API guards (`validate_new_link` / `link_weighted`) already
  rejected `origin == dest` with `LinkError::SelfLoop` before calling
  `check_link` (even under `unchecked`). `Multitree::check_link` and
  `Dag::check_link` now reject `origin == dest` with `LinkError::SelfLoop`
  as their first O(1) check (defense-in-depth); `DateRooted` inherits the
  guard through delegation, its date rule still running first
  (`CannotUnrootDateNode` wins on a self-loop to a date node). **Public API
  behavior unchanged** — only direct trait calls change (`Ok` →
  `Err(SelfLoop)`). Rustdoc aligned (trait, both impls, `Multitree` struct,
  `DateRooted` check order); 5 integration tests in
  `tests/c5_check_link_selfloop.rs` (anti-drift: removing the guard fails
  tests 1-3). Produced by a 3-agent batch pipeline (Criterion baseline →
  modification → after-measurement + readonly verification, verdict
  CONFORME); same-session interleaved A/B medians within ±2 % on all 5
  `validate_new_link` benches — the O(1) guard is perf-neutral (the
  cross-session +5-12 % deltas were machine drift).
- *(validation)* **`DanglingLink` witness for a dangling parent reference is now
  in link direction** (`from = p`, `to = id`, the parent→node link), consistent
  with `DuplicateLink`/`AsymmetricLink` — it was inverted (`from = id`,
  `to = p`) in the parents loops of `validate_structure` and
  `first_dropped_by_compact_ids`. Child references were already correct.
  Pinned by `dangling_parent_witness_is_in_link_direction` (lot 20 MINEUR).
- *(model)* **`lowest_common_ancestor` (singular) violated its smallest-id
  contract in multi-root forests (MAJOR)** — the level-order BFS assumed all
  lowest common ancestors sit at the same BFS depth, which is false in a
  forest: in `1→2→4, 3→4, 1→5, 3→5` (a valid multitree), the LCAs of (5, 4)
  are {1, 3} at depths 2 and 1, and the BFS returned `Some(3)` instead of the
  documented `Some(1)`. After the fast paths, the singular API now delegates
  to `lowest_common_ancestors(a, b).first()` (the plural API computes the full
  set sorted by id). Regression test with the asymmetric counter-example
  (`check_invariants().is_empty()`, `!has_diamond()`) in
  `tests/lca_multi_root.rs`. Note: the incomparable case now pays the plural
  API's cost (common ancestors + minimality filter) for correctness.
- *(entropy)* **`in_degree_entropy` computed the OUT-degree entropy (MAJOR)** —
  the loop accumulated a map `parent → number of nodes listing it as parent`,
  which is the parent's out-degree, not the node's in-degree. On the valid
  asymmetric graph `1→2, 1→3, 2→4` it returned 1.5 bit (out-degree histogram
  {0:2, 1:1, 2:1}) instead of the true in-degree entropy 0.811278 bit
  (in-degrees [0,1,1,1], histogram {0:1, 1:3}); the normalized variant gave
  0.75 instead of 0.405639. The histogram is now built directly from each
  node's count of **existing** parents (dangling parents still ignored,
  fail-closed; the old `nodes().len() - indeg.len()` subtraction is gone).
  The probe that locked the buggy value (`probe_in_degree_entropy_coherent_
  graph_preserved`, expecting 1.5) is replaced by an independent oracle
  (`probe_in_degree_entropy_asymmetric_oracle`) that pins 0.8112781244591328
  from a hand-written in-degree list. Star/path unit tests are symmetric and
  could not distinguish in- from out-degree — they still pass.
- *(io)* **`auto_from_node_link_json` / `auto_from_graphml`: the cyclic branch
  short-circuited validation (MAJOR)** — both auto-dispatched importers returned
  the `AutoImport::Cyclic` witness without calling the fail-closed reader, so
  the reader's constraint-independent guarantees escaped on cyclic input:
  duplicate node ids (node-link JSON; classification dedups ids), undeclared
  endpoints (both formats; GraphML added fresh ids for classification),
  self-loops, duplicate links/edges and invalid payloads. Structural
  validation now runs **before classification** on every path: id range,
  duplicate node ids, undeclared endpoints, self-loops and duplicate
  links/edges are rejected with the reader's error variants; payloads are
  validated by the reader on the graph branches and explicitly on the cyclic
  branch before the witness (`make_payload` is still called exactly once per
  node on every path). Behavior change: cyclic inputs violating the reader's
  structural contract now return the structured error instead of a witness.
  Tests: 6 node-link JSON + 6 GraphML cyclic-invalid cases (all fail on the
  pre-fix code) plus valid-cyclic controls pinning the witness and the
  single `make_payload` call per node. `routed_*` importers are unchanged
  (their petgraph branch tolerating undeclared endpoints is documented).
- *(io)* **`routed_from_node_link_json` / `routed_from_graphml`: the petgraph
  branch short-circuited validation (MAJOR, follow-up of MR #140 which
  explicitly left `routed_*` unchanged)** — the fully routed importers built
  cyclic input directly from the parsed document without the reader's
  constraint-independent guarantees, so self-loops, duplicate links/edges and
  invalid payloads were **silently accepted** on the petgraph branch (self-loop
  edges, parallel edges, payload id mismatches stored without error) while
  `auto_from_*` rejects the same inputs. Self-loops and duplicate links/edges
  are now rejected **before classification** on every path
  (`InvalidLink(SelfLoop)` / `InvalidLink(AlreadyExists)`), and the payload
  contract is enforced explicitly on the petgraph branch
  (`InvalidPayload`; `make_payload` is still called exactly once per node,
  including nodes added on the fly). The documented routing escape hatch is
  **kept**: undeclared endpoints remain tolerated on the petgraph branch only
  (added on the fly with an empty label) — on the graph branches the reader
  still rejects them, so that single defect remains branch-dependent by
  design. Behavior change: cyclic inputs carrying self-loops, duplicate
  links/edges or invalid payloads now return the structured error instead of
  a petgraph graph. Tests: 8 rejection cases (5 node-link JSON + 3 GraphML,
  all fail on the pre-fix code) plus controls pinning the kept escape hatch
  (1 new GraphML control; the JSON control pre-existed).
- *(centrality)* **Centralities on incoherent graphs counted dangling ids
  despite the documented "skipped" contract (MAJOR, pre-existing to P6)** —
  the shared `bfs_distances` helper deliberately keeps dangling ids in its
  distance map (its own pinned contract, relied on by
  `descendant_ids`/`ancestor_ids`), but `ancestor_distances` reused it
  without filtering and Brandes' `accumulate_from` let dangling children
  into `dist`/`sigma`/`preds`. Measured pre-fix: on 1→2 with a fictitious
  parent 99 on 2, `harmonic_centrality(2) = 2.0` and
  `closeness_centrality(2) = 2.0` instead of 1.0 (beyond the
  Wasserman–Faust bound); on 1→2→3 with a dangling child 99 on 2,
  `betweenness_centrality(2) = 2.0` instead of 1.0 (phantom target credit).
  Fix: `ancestor_distances` filters the map to existing nodes, and
  `accumulate_from` skips dangling children at discovery — `bfs_distances`
  itself is unchanged (its inclusion contract stays pinned).
  `degree_centrality*` already filtered and is untouched. Behavior change on
  incoherent input only: coherent graphs are bit-identical. Tests:
  `tests/centrality_dangling.rs` (6 tests written phase-0 against the
  unfixed code — 5 failed with exactly the values above), including the
  invariant oracle « adding dangling ids must not change any centrality »
  on seeded random DAGs.

- *(model)* **Non-breaking refactor — `model.rs` split into `src/model/`**
  (chantier A4, PR #155–#168): types, graph, closure, queries, algos,
  hashing, serde and regression tests moved into module files; the public
  API is unchanged (reexports preserved), MSRV 1.89 intact.

### Documentation
- *(docs)* **Clarified the WL fingerprint contract** (PR #172, names
  updated by this PR): `wl_fingerprint` and `wl_fingerprint_fast` are not
  canonical forms or isomorphism proofs; equal fingerprints do not imply
  isomorphism, including the documented alternating C8 vs 2×C4 collision.
  They are not cryptographic identifiers or persistent identifiers
  guaranteed across toolchains/releases. Corrected the fast-path description
  to exactly 2 bidirectional WL rounds, aligned the rustdoc and README EN/FR,
  and removed the implication that these fingerprints can serve as Merkle/CAS
  content identifiers in `docs/domaines.md` and `docs/domaines.fr.md`. No
  algorithm change; the public renames are covered by the Breaking entry above.
- *(docs)* **Claims-verification pass fixes** (2026-12-30 audit of documented
  claims vs code, `origin/master` `6234e5e`): migrated `docs/architecture.md`
  / `docs/en/architecture.md` / quickstarts to the post-chantier-A2 `NodeData`
  (identity + labelling only, adjacency in `Graph::adj` read via
  `Graph::children`/`Graph::parents`); annotated the [Unreleased] entries
  superseded by chantier A2 (`try_add_node`'s vacuous `UnexpectedAdjacency`,
  removed `Node::parents()`/`children()` getters, `PayloadNode` adjacency);
  marked the raw classifier + owned conversions as delivered in
  `docs/roadmap{,.fr}.md`; fixed the `io` feature doc in `src/lib.rs`
  (also `graphml`), the stale `bottom_up_labels` rustdoc and a broken
  intra-doc link to the A2-removed `NodeData::add_child` (`src/entropy.rs`), documented
  `day_bounds`'s `[start, end)` interval, corrected the entropy "damping
  factor 0.15" terminology (lazy/teleport probability), aligned the
  `dag_longest_path`/`count_paths` complexity claims (O((V+E) log V) with the
  heap-based Kahn sort included), refreshed the README performance figures
  (migration notes range, 665 ms → 39–57 ms at v0.7.0, current ~4.5 µs/link),
  completed `docs/algorithmes.md` (missing
  `topological_generations`/`lexicographical_topological_sort`/`to_dot`/
  `try_*` entries), documented `examples/onemax_lineage.rs` and
  `examples/bench_topological_order.rs` in `docs/exemples.md`, added
  `domaines.md` to the `docs/README.md` index, and fixed the CIDR
  "20 000 lookups" formulation (runtime check vs the 12 000-query automated
  test). Known open item left for maintainer arbitration: the Cormen
  chapter reference for `dag_longest_path` (ch. 24.2 in `docs/references.md`
  vs ch. 24.5 in `src/shortest_path.rs`).
- *(model)* **Corrected the "unique path ⇒ unique LCA" claims** (plan note
  2026-12-29): path uniqueness holds between *comparable* nodes only, and the
  LCA is unique only when the common ancestors are comparable (single root per
  component); with several roots, several incomparable LCAs are possible.
  Fixed the rustdoc of `is_ancestor`, `lowest_common_ancestor`,
  `lowest_common_ancestors` and `Multitree`, plus `docs/architecture.md`,
  `docs/en/architecture.md`, `docs/algorithmes.md`, README EN/FR. The `meld`
  doc was audited and needs no change (validation keeps the result a strict
  multitree regardless of the root count).
- *(constraints)* Documented explicitly that trees and forests are special
  cases of `Multitree` (rustdoc of `Multitree`, `ConstraintClass::Multitree`
  and `classify_raw_structure`; README EN/FR; `docs/architecture.md` +
  `docs/en/architecture.md`). No behaviour change.
- *(tests)* `classify_forest_as_multitree` (tests/model.rs) and
  `auto_json_forest_dispatches_to_multitree` (tests/io.rs): a disconnected
  forest classifies as `Multitree` through both `Graph::classify_constraints`
  and `classify_raw_structure`, and routes to the `Multitree` branch of
  `auto_from_node_link_json`.
- *(random, validation)* the 4 public generators (`try_random_multitree`,
  `random_multitree`, `try_random_dag`, `random_dag`) now document the effect of
  the `unchecked` feature (multitree results may then contain diamonds; DAG stays
  acyclic by construction). The `ValidationError` enum doc is trimmed and now
  documents `#[non_exhaustive]` and the link-direction witnesses (lot 20
  MINEURs).

## [0.17.0] — 2026-12-25

### Changed
- *(ci)* **Issue #4 — RUSTSEC-2026-0192 resolved**: the TUI snapshot glyph
  rendering (`examples/tui.rs`) migrated from `ab_glyph` to **skrifa**
  (Google Fonts « fontations », RustSec's recommended alternative; its
  read-fonts parser has no ttf-parser in the chain). `ttf-parser` is no
  longer in the dependency tree and `cargo audit` is clean. Glyph outlines
  are rasterized by a small custom non-zero-winding scanline pen with 4x
  vertical supersampling (~200 lines in the example); snapshot output
  verified visually equivalent to the ab_glyph rendering (same glyph
  positions, ~1% pixel differences on anti-aliased edges only).
- *(date)* **BREAKING** — the `time` dependency is now **opt-in** behind
  the new `dates` feature (`dates = ["dep:time"]`), aligning the
  dependency model with petgraph's (minimal pure-runtime core, everything
  else behind features). Without `dates`, the default dependency tree
  drops from 21 to 17 crates: `time` (and its `libc`/`num_threads`/
  `deranged`/`powerfmt`/`time-macros` chain) is gone entirely.
  - Behind `dates`: the whole `date` module (`parse_date`, `format_date`,
    `DateRange`, `parse_date_flexible`, `day_bounds`, `today`,
    `now_timestamp`, `ts_to_local`, `format_ts_local`, `local_offset`,
    `ymd`…), `Node::is_completed_on_date` and `model::today()`.
    Users of these items must add `features = ["dates"]`.
  - **Unchanged in all configurations**: `is_date_name`,
    `validate_node_name` (the "date format names are reserved" rule),
    `Node::is_date_node` and the `DateRooted` combinator no longer depend
    on `time` — `is_date_name` is re-implemented as a hand-rolled strict
    `YYYY-MM-DD` calendar check (proleptic Gregorian leap years), with a
    parity test against `time`'s parser (all years 0000-9999 for
    February, all month/day shapes for representative years, format edge
    cases) running when `dates` is enabled. Same graph validates the same
    way whether or not `dates` is on.
  - Also unblocks a future `no_std` core (`time` was the known blocker).

### Added
- *(io)* `routed_from_node_link_json` / `routed_from_graphml` + `RoutedImport`
  — **completes issue #7**: fully routed imports. Like the `auto_from_*`
  readers, but cyclic data is routed to a **`petgraph::Graph`** (feature
  `petgraph-compat` required) instead of a bare witness: petgraph node
  indices are sequential in declaration order, the mirt id lives in the
  payload, undeclared endpoints are added on the fly (documented routing
  behavior), duplicate ids still rejected upfront. The `auto_from_*`
  API is unchanged.
- *(model)* `Graph::classify_constraints()` + `ConstraintClass` — structural
  constraint classification (issue #7, "detect" part): tells whether a
  graph's structure satisfies the strict `Multitree` invariants, only `Dag`
  (acyclic with diamonds), or contains a directed cycle (outside mirt's
  perimeter) — each with a **witness** (diamond pair with two distinct
  paths, or a cycle in link order). Deterministic; reads the payload
  adjacency so it works on incoherent/unvalidated data. Cycle detection via
  Kahn + parent-walk witness extraction; diamond detection via the
  disjoint-ancestor rule (same rule as `link_weighted`), cross-validated
  against the existing validation on 270 seeded random DAGs.
- *(io)* `auto_from_node_link_json` / `auto_from_graphml` + `AutoImport` —
  auto-dispatched readers (issue #7, "detect + dispatch"): classify the
  imported structure first, then build under the **loosest constraints that
  accept it** (`Multitree` or `Dag`); cyclic input returns the witness cycle
  without building a graph (routing to petgraph remains the follow-up).
- *(model)* `intersection(other)` + `difference(other)` — completes the
  set-operation family (A7) alongside `union`: common nodes/links (payloads
  and weights cloned from `self`) and self-minus-other (pendant links
  dropped), both fail-closed through `link_weighted` on incoherent inputs,
  deterministic (ascending id order), networkx semantics. The node set of
  `self` is partitioned into the two (their `union` rebuilds it);
  property-tested on seeded random DAGs including exact kept/dropped link
  semantics and reflexive exact rebuild.
- *(model)* `max_antichain()` + `min_chain_cover()` — the Dilworth pair
  deferred from #41: maximum antichain of the reachability poset and
  minimum chain partition, both computed from one maximum bipartite
  matching on the comparability graph (strict transitive closure, Kuhn's
  deterministic augmenting paths) with König's alternating-reachability
  reconstruction. Both counts equal `n − m` (Dilworth's duality).
  Deterministic (ascending id order). Property-tested against brute-force
  subset enumeration on 960 seeded random DAGs (n ≤ 8) plus duality and
  partition-validity checks on random multitrees. No new dependency.
- *(io)* New module `io` (feature `node-link-json`): `from_node_link_json(json,
  make_payload)` — fail-closed node-link JSON reader, symmetric of
  `to_node_link_json` and compatible with networkx `node_link_data` exports
  (extra fields ignored). Duplicate node ids rejected
  (`NodeLinkError::DuplicateNode`); every link goes through `link_weighted`
  so cycles, diamonds (strict constraints) and unknown endpoints are
  rejected (`NodeLinkError::InvalidLink`) — no partial graph. Payload
  construction delegated to a closure (labels are opaque strings — the
  export writes Debug representations). Ids must be non-negative integers;
  weights are not carried by the format (`E::default()`). Optional feature
  to keep the default build dependency-free (serde_json was already a
  dev-dependency — no new crate in the tree); under `unchecked`, constraint
  validation is skipped like `link_weighted`. Part of #42 (phase 5,
  milestone v0.21.0); GraphML reader pending an XML-parser dependency
  decision. Also re-arbitrates issue #15 for the reader path: readers
  validate at import time.
- *(io)* `from_graphml(xml, make_payload)` (feature `graphml`) — fail-closed
  GraphML reader, symmetric of `to_graphml` and tolerant of real-world
  dialects (yEd/Gephi/networkx: string ids, namespace prefixes, unknown
  elements/attributes ignored, edges before nodes, expanded `<edge></edge>`
  form). GraphML string ids are mapped to internal ids sequentially in
  declaration order; `make_payload(internal_id, original_id, label)` receives
  both. Only directed graphs are accepted (`edgedefault="undirected"` is
  rejected, fail-closed); duplicate ids, missing attributes, undeclared
  endpoints and constraint-violating links are rejected with structured
  errors (`GraphMlError`) — no partial graph. XML entities (predefined +
  numeric) are resolved in labels; unknown entities are rejected. The XML
  parser (`quick-xml` 0.43, MIT, MSRV 1.86, no default features) is an
  **optional dependency**, enabled only by the `graphml` feature — per the
  maintainer's dependency policy (same as `dates`), keeping the default
  tree at 17 crates. Closes the GraphML part of #42.
- *(model)* Add `count_paths(from, to)` (DP path counting over a
  topological order, O(V+E), saturating at u64::MAX; `count_paths(a,a)=1`,
  unknown endpoints 0), `all_topological_sorts(limit)` (backtracking Kahn
  enumeration with a **mandatory limit guard** — `TopologicalSortsError::LimitExceeded`
  as soon as a (limit+1)-th sort would exist; deterministic ascending-id
  order), `is_antichain(nodes)` (pairwise incomparability, O(k²);
  unknown ids → false), `contract_nodes(keep, merge)` (atomic
  clone-on-write contraction, every redirected link validated against the
  graph's `Constraints` — cycle/diamond creation fails with
  `ContractError::InvalidLink` and leaves the graph unchanged; keep↔merge
  edges dropped as self-loops, duplicate redirected edges skipped, weights
  preserved), and `union(other)` (disjoint union, `UnionError::NodeIdConflict`
  on shared ids, fail-closed link re-validation) — closes #41 (phase 4 of
  the jgrapht-rs-inspired plan, milestone v0.20.0). Max-antichain
  (Dilworth/matching on the transitive closure) deferred, see issue #41.
  Tests: known values + property tests vs `paths_between` enumeration
  (count_paths) and edge-respect validation (topological sorts) on seeded
  random DAGs; atomicity tests for failed contractions.
- *(community)* Add `label_propagation_communities(seed)` (Raghavan et al.
  2007) and `louvain_communities(seed)` (Blondel et al. 2008) — closes #40
  (phase 3 of the jgrapht-rs-inspired plan, milestone v0.19.0). Both detect
  communities on the shared undirected projection and return partitions
  compatible with `modularity`, deterministically relabeled 0..K and
  **deterministic given the seed**. Label propagation: asynchronous updates
  in seeded shuffled order, most frequent neighbor label (ties → smallest
  label), stop at stability or 100 rounds. Louvain: local moving with the
  exact incremental modularity gain (never decreases Q) + aggregation into
  weighted super-nodes with self-loops, until no further reduction.
  Verified on the two-triangles graph (known optimum Q = 5/14 recovered for
  seeds 1..=5 by both), determinism tests, and property test
  Q(louvain) ≥ Q(singletons) on seeded random DAGs. `Rng` (xorshift64*)
  made `pub(crate)` with a `shuffle` helper for the seeded orderings.
- *(structure)* New module `structure` — closes #39 (phase 2 of the
  jgrapht-rs-inspired plan, milestone v0.18.0): `core_number` (k-core
  decomposition on the undirected projection, min-degree elimination with
  a lazy heap + max-with-removed-neighbors correction, Batagelj–Zaversnik),
  `degeneracy`, `clustering_coefficient` (local, Watts–Strogatz) and
  `transitivity` (global). All on the undirected projection, networkx
  semantics, best-effort on incoherent graphs. Property-tested against
  naive iterative pruning (cores) and triple enumeration (triangles) on
  seeded random DAGs.
- *(refactor)* Extract the undirected projection into a shared internal
  helper `src/projection.rs` (`UndirectedProjection`), now used by
  `community::modularity` (behavior unchanged, tests green) and the new
  `structure` module — single semantics for all undirected-projection
  measures.
- *(centrality)* Add `closeness_centrality`, `harmonic_centrality`,
  `degree_centrality` + `in_degree_centrality`/`out_degree_centrality`
  (module `centrality`) — closes #38 (phase 1 of the jgrapht-rs-inspired
  plan, milestone v0.17.0). Incoming semantics for directed graphs
  (networkx default): closeness uses the Wasserman–Faust improved formula
  `((r-1)/s) * ((r-1)/(n-1))` (scales down nodes only a fraction of the
  graph reaches), harmonic sums `1/d(u→v)` over reachable ancestors
  (robust to disconnected graphs), degrees normalized by `n-1`.
  O(V·(V+E)) via one BFS over parents per node; best-effort on incoherent
  graphs. Property-tested against a naive all-pairs BFS reference and
  against the weights map (degrees) on seeded random DAGs. Eigenvector
  centrality deliberately skipped: a DAG adjacency matrix is nilpotent,
  power iteration is degenerate.
- *(petgraph-compat)* Implement `NodeCount` (on `Graph`), `IntoEdges` and
  `IntoEdgesDirected` (on `&Graph`, best-effort: unknown nodes yield empty
  iterators, no panic) — closes #44. Newly verified by compile **and run**
  on holed/1-based ids (petgraph 0.8.3, `tests/petgraph_compat.rs`):
  `all_simple_paths`, `dijkstra`, `bidirectional_dijkstra`, `astar`,
  `bellman_ford` (+ `find_negative_cycle`), `spfa`, `johnson` (all-pairs),
  `min_spanning_tree` (+ `_prim`), `dsatur_coloring`, `maximum_matching`.
  `page_rank`, `k_shortest_path`, `articulation_points` also unlock but
  require **compact ids** (0..n, cf. `compact_ids()`) — they allocate by
  `node_count()` and index by `to_index()`, same sharp edge as petgraph's
  `StableGraph`. `NodeCompactIndexable` is deliberately **not** implemented
  (stable ids with holes; petgraph excludes its own `StableGraph` too), so
  `connected_components`/`floyd_warshall` stay unavailable — use `johnson`
  for all-pairs. Max flow (`ford_fulkerson`/`dinics`) needs
  `EdgeCount`/`EdgeIndexable`/`DataMap` (out of scope).
- *(tests)* Add `tests/petgraph_compat.rs` — permanent executable
  counterpart of `docs/petgraph-compat.md`: the verified algorithm surface
  on holed and compact graphs, so the documented surface cannot drift.

### Documentation
- *(docs)* Add `docs/petgraph-compat.md` (+ FR) — verified surface of the
  `petgraph-compat` feature: algorithms compile- and run-checked on `&Graph`
  against petgraph 0.8.3 (2026-12-22): toposort, SCC (tarjan/kosaraju),
  reachability, `is_cyclic_*`, `is_bipartite_undirected`,
  `dominators::simple_fast`, `bridges`, `greedy_matching`, DOT export.
  Documents the algorithms **not** available on `&Graph` today and why
  (missing `IntoEdges`/`NodeCount`/`NodeCompactIndexable`/
  `GetAdjacencyMatrix` impls; `GraphIndex`-bound algorithms blocked by
  design). Corrects the previous « every petgraph algorithm runs directly »
  overclaim in the module rustdoc, `Cargo.toml` feature comment and
  READMEs (docs only, no behavior change).
- *(docs)* Roadmaps EN/FR: mark the petgraph-compat documentation item
  done, reference the integration-plan milestones v0.17.0–v0.21.0
  (issues #37–#42) on the remaining gap items, and add **jgrapht-rs**
  (official Rust port of JGraphT, crate `jgrapht` 1.0.2) to the library
  comparison — covers most algorithmic gaps but not mirt's core
  differentiators (strict multitree, `Graph<C: Constraints>`, `DateRooted`,
  date/entropy modules, transactions); EPL-2.0/LGPL-2.1 license and young
  adoption make it a complement, not a dependency. Closes #37.

## [0.16.0] — 2026-12-21

### Added
- *(community)* Add `modularity(partition)` (module `community`) —
  Newman-Girvan modularity Q of a user partition on the undirected
  projection (networkx semantics), with structured `ModularityError`
  (missing/unknown nodes) and edgeless-graph handling. Property-tested
  against the double-sum definition on seeded random DAGs. Building block
  for the planned Louvain community detection; part 1 of the communities
  track from the 2026-12-21 library comparison.
- *(centrality)* Add `betweenness_centrality()` +
  `betweenness_centrality_normalized()` (module `centrality`) — Brandes'
  O(V·E) unweighted directed betweenness; highlights bottlenecks/hubs
  (networkx/igraph semantics; petgraph lacks it). Property-tested against
  a naive all-shortest-paths enumeration on seeded random DAGs. Closes the
  top gap of the 2026-12-21 library comparison (roadmaps EN/FR).
- *(examples)* Add `examples/cidr_lpm.rs` + shared `examples/demos/cidr.rs` —
  IP network analysis demo: a CIDR routing table modeled as a prefix
  containment tree on `Graph<Multitree>` (custom `NodeData` payload),
  longest prefix match by tree descent O(depth) vs naive O(n) scan
  (validated identical on 20 000 seeded random lookups; measured ~2x at
  1 000 prefixes, ~10x at 10 000, release), deepest common covering prefix
  of two hosts via `lowest_common_ancestor` on `/32` host routes, DOT
  export. Data helpers: `FromStr` for CIDR literals (`"10.1.2.0/24"`,
  bare IP = `/32` host route, host bits zeroed), `Prefix::host`, subnet
  anatomy (`broadcast`, `wildcard`, `first_host`/`last_host`, `hosts()`,
  `host_count()` — with RFC 3021 `/31` and `/32` edge cases),
  `subnets(new_len)` lazy splitting, and `summarize()` — the smallest
  prefix covering a set of prefixes (summary route / aggregation).
  Documented in `docs/exemples.md`, `docs/domaines.md` and READMEs.
- *(binder)* Add `binder/exemples.ipynb` — replayable examples notebook
  (Rust/evcxr kernel) with inline SVG graphs: task DAG, `Multitree` vs `Dag`
  constraints (diamond/cycle), queries (plural LCA, ancestors, longest path
  highlighted in red), degree entropy + seeded `random_dag`, DOT/JSON exports.
  Zero-dependency SVG renderer (topological-generations layout, `Viz` wrapper
  with `evcxr_display()`). Documented in `docs/exemples.md` and READMEs.

### Changed
- *(docs)* Add a « Library comparison — remaining gaps » section to the
  roadmaps (EN/FR), audit 2026-12-21: mirt master cross-checked against
  petgraph 0.8 (verified in the cargo registry), networkx, igraph and
  rustworkx — 11 audit mechanisms now delivered, remaining gaps prioritized
  (betweenness centrality, Louvain communities, petgraph-compat surface
  docs, k-core/clustering, readers, structural items).
- *(binder)* Slim the demo Docker image (`binder/Dockerfile` +
  `binder/Dockerfile.base`): no dev-profile debuginfo
  (`CARGO_PROFILE_DEV_DEBUG=0`), incremental artifacts and cargo registry
  caches dropped after builds, registry re-opened for the runtime user —
  measured 2026-12-21 on disk: base image ~2.45 GB → ~1.74 GB (-29 %),
  full demo image ~5.06 GB → ~3.0 GB (-41 %; compressed 1.13 GB → 690 MB).
  Notebook execution re-verified end-to-end on the slim image.

## [0.15.0] — 2026-12-21

### Added
- *(validation)* Add `validate_global()` + `GlobalConstraints` trait — structured whole-graph validation (plan phase 1, PR #21)
- *(builder)* Add `GraphBuilder` — declarative batch construction, fail-closed (plan phase 2, PR #22)
- *(transaction)* Add `GraphTransaction` clone-on-write MVP + migrations (plan phase 3, PR #23)
- *(model)* Add `try_compact_ids()` — strict variant refusing incoherent input

Whole-graph validation, declarative builder and atomic transactions — the
integration plan prepared from the Radiate analysis (PR #20–#23):

- **`validate_global()` + `GlobalConstraints`** (PR #21): structured
  whole-graph validation with witnesses (`ValidationError`,
  `#[non_exhaustive]`), in a trait separate from `Constraints` so external
  implementors are unaffected. `check_invariants()` unchanged. Deterministic
  witnesses, no panic on incoherent input, expected O(V+E) structural checks.
- **`GraphBuilder`** (PR #22): accumulate a typed `BuildOp` journal
  (references before declaration allowed), materialize at `build()` through
  crate-private raw primitives, return the graph only after
  `validate_global()` succeeds (fail-closed). `BuildError` carries the
  offending operation index. `build()` keeps the closure dormant (phase-0
  decision), `build_with_closure()` opt-in rebuilds it. Measured: ~57x
  faster than checked link-by-link on reverse-order builds (856 ms → 15 ms
  at n=1000 dense), ~2.7x slower on forward orders — cost assumed and
  documented in [docs/benchmarks.md](docs/benchmarks.md).
- **`Graph::transaction()`** (PR #23): clone-on-write MVP — operations on a
  private clone, `commit()` / `rollback()` / `commit_with(validator)`; the
  original (nodes, weights, adjacency **and incremental closure**) is
  strictly unchanged on any error. `duplicate_subtree` and `meld` migrated
  (a mid-write `DateRooted` graft failure now leaves the graph unchanged —
  regression test added); `try_compact_ids()` strict variant added.
  Overhead ~2% over direct execution on 100 validated links (clone-only
  257 µs at n=1000); the optimized in-place journal stays reported pending
  measurements.
- **Phase 0** (PR #20): closure characterization — 11 tests locking the
  current behavior, doc comments fixed (no automatic/lazy closure rebuild
  exists), Criterion baseline documented; decision: `Graph::default()` keeps
  `closure_valid = false` (dormant closure, explicit `rebuild_closure()`
  opt-in). Also fixed: deterministic cycle witnesses (`find_cycle` sorted
  starts).

No breaking change (cargo-semver-checks: all checks pass). MSRV 1.89
preserved, no new dependency.

### Tests
- *(model)* Phase 0 closure characterization — tests, doc fixes, Criterion baseline (PR #20)
- *(validation)* 19 tests for `validate_global` — unit + integration, incl. 100k-deep graph without stack overflow, property test vs `check_invariants` (PR #21)
- *(builder)* 18 tests for `GraphBuilder` — incl. property test vs link-by-link on random op sequences (PR #22)
- *(transaction)* 21 tests for transactions — atomicity incl. closure, rollback, commit validators, property test tx vs direct (PR #23)

### Documentation
- *(benchmarks)* Closure policy baseline (phase 0), GraphBuilder baseline (phase 2), transaction baseline (phase 3) — [docs/benchmarks.md](docs/benchmarks.md) (+ FR mirror)
- *(readme)* Features list updated — `validate_global`, `GraphBuilder`, transactions, `try_compact_ids`

## [0.14.1] — 2026-12-21

### Fixed
- *(model)* Security audit lot C — XML escaping, polynomial transitive_reduction (alerts #4, #6)

Security audit lot C (PR #18), completing the 14-alert code-scanning
audit started in v0.14.0:

- **`to_graphml` XML injection (alert #4, CWE-91)**: labels and ids are
  now XML-escaped (`&`, `<`, `>` in content, plus `"` in attributes) — a
  payload whose `Debug` output contains XML markup can no longer inject
  elements into the GraphML export.
- **`transitive_reduction` exponential complexity (alert #6, CWE-407)**:
  redundancy is now decided by a reachability query (early-exit BFS)
  instead of enumerating all paths — polynomial on any input instead of
  exponential (2^k) on stacked diamonds of a general DAG. Same semantics
  on valid graphs, and ~28% faster on the n=1000 benchmark (140 ms →
  102 ms).
- Alert #5 (`to_dot`) dismissed as false positive for the default payload
  (constraint documented in the doc-comment); issue #15 (validating
  `Deserialize`) closed as not planned — a security note in the `Graph`
  doc now recommends calling `check_invariants()` after deserializing
  untrusted input.

### Changed
- *(shortest_path)* Recover security-guard overhead on longest paths
- *(model)* Remove Kahn done-set — the indeg map carries the traversal state
- *(shortest_path)* Filter phantom endpoints at end selection instead of per-edge guard

Performance follow-ups (PR #16, #19) recovering the constant-factor cost
of the v0.14.0 security guards, without weakening any guarantee (all
regression tests pass). Measured against the v0.13.0 baseline: every
benchmark is now **at or below the pre-fixes baseline** (within the ±5%
noise band), and `dag_longest_path_weighted` is **63% faster** than
before any fix. Details: [docs/benchmarks.md](docs/benchmarks.md).
No public API change (cargo-semver-checks: 208/208 checks pass).
Behavior differences remain confined to incoherent inputs (documented in
doc-comments); valid graphs are unchanged.

### Documentation
- *(benchmarks)* Security-audit fixes perf impact + PR #16 follow-up measurements
- *(roadmap)* Mark security audit lot C resolved (PR #18, issue #15 closed)
- *(benchmarks)* Update with PR #19 follow-up results — all benches at or below v0.13.0 baseline

New [docs/benchmarks.md](docs/benchmarks.md) (+ FR mirror) documenting
the security-fixes performance impact, the follow-up recoveries, and
reproduction commands.


## [0.14.0] — 2026-12-21

### Added
- *(binder)* Zero-install interactive demo (Binder + Codespaces)

### Fixed
- *(model)* Has_back_edge detects cycles in disconnected components
- *(model)* Meld gives fresh ids on conflict and preserves payload
- *(petgraph-compat)* Node_bound accounts for stable ids and holes
- *(model)* Traversals terminate on incoherent graphs (alerts #2, #1/#14)
- *(model)* Never panic on dangling ids (alerts #7, #10, #11, #12)
- *(shortest_path)* Ignore orphan weights and bound path reconstruction (alert #9)

Security audit (GitHub code-scanning, 14 `ai-scan/*` alerts): lots A and B
fix 11 of them — functional bugs (meld conflict condition, `node_bound`
contract, `has_back_edge` blind spot) and DoS/panic hardening on graphs
deserialized without validation (Kahn traversals re-queue loop/OOM, `height`
stack overflow, dangling-id panics in hashing/`compact_ids`/`backprop`/
`sort_children`, orphan-weight phantom edges in `dag_longest_path_weighted`).

**Behavior changes, only on invalid/incoherent inputs** (valid graphs are
unchanged; details in the doc-comments): `meld` gives a fresh id on conflict
(aligned with its documentation); topological orders append cycle nodes at
the end so every node appears exactly once; `compact_ids` drops dangling
links and orphan weights; `dag_longest_path_weighted` ignores weights that
back no real link. Remaining audit items (lot C) are tracked in milestone v1
(issues #12–#15).

### Documentation
- *(readme)* Move Binder/Codespaces badges up to the top badge row
- *(readme)* Add GESIS BinderHub backup mirror link
- *(roadmap)* Refresh EN+FR — fix dates, add v0.11.1, update planned items
- *(changelog+roadmap)* Align release dates to local CET convention
- *(contributing)* PR workflow now in effect (was 'target state')
- *(agents)* Document local CI tools and new tooling configs

### CI
- *(binder)* Use prebuilt base image from ghcr (plan B mybinder timeout)
- *(binder)* Add OCI source label linking base image to the public repo
- *(release)* Add release-plz dry-run workflow and config

### Miscellaneous
- *(manifest)* Remove redundant package.homepage from Cargo.toml
- *(changelog)* Add git-cliff config and document changelog generation

### Acknowledgments
- Thanks to **@Song-d-s** for the first external contribution (PR #8,
  manifest cleanup) — merged in this release.


## [0.13.0] — 2026-12-20

### Added
- `examples/vault_health.rs` — vault health diagnostic for markdown vaults
  (Obsidian/Logseq/clin-rs): orphan notes, broken wikilinks with
  "did you mean" suggestions, hub notes (top-N by degree), direct and
  transitive backlinks, and a **constraint verdict** — which mirt constraint
  the vault's link structure satisfies, or how many links a `Graph<Dag>`
  import would silently drop. The full-fidelity graph layer is a petgraph
  `StableGraph` (cycles included): cyclic detection and strongly-connected
  clusters. Text report plus `--json` output. Requires the `petgraph-compat`
  feature.
- `examples/demos/vault.rs` — shared, graph-agnostic markdown vault parser:
  wikilinks with line numbers, alias `|` / fragment `#` stripping, fenced
  code block and inline code skipping, resolution against frontmatter
  `title:` + file stem (clin's resolution model), path-segment fallback.

### Changed
- `examples/vault_import.rs` refactored onto the shared parser. Graph
  construction is unchanged (kept/cyclic counts identical on the mirt vault);
  false-positive "dangling" links coming from code blocks are eliminated.
- CI: new `cargo test --examples --all-features` step (the default
  `cargo test` target selection does not run example `#[test]` functions);
  `actions/checkout@v4` → `@v7` and `codecov/codecov-action@v5` → `@v7`
  (eliminates the Node.js 20 deprecation warnings).
- Dev-dependencies: `image` restricted to its `png` feature (TUI snapshots
  are PNG-only) — removes the unmaintained `paste` crate
  (RUSTSEC-2024-0436) and the whole AV1 chain from the dev tree.
- `deny.toml`: documents the accepted informational advisory
  RUSTSEC-2026-0192 (`ttf-parser` unmaintained, dev-only via `ab_glyph`).

No public API change in this release (examples, CI and dev-dependencies
only).

## [0.12.0] — 2026-12-20

### Added
- `examples/phylo.rs` — phylogenetic tree example with minimal Newick parser.
  Demonstrates MRCA (Most Recent Common Ancestor) queries, clade analysis,
  depth/distance from root, topological generations, and hybridization
  detection via `has_diamond()` in phylogenetic networks (`Graph<Dag>`).
- Phylogenetics added to application domains documentation (`docs/domaines.md`).

## [0.11.1] — 2026-12-20

### Fixed
- TUI snapshot PNGs were all-white: `Color::Reset` mapped to white for both
  foreground and background, producing invisible white-on-white text.
  Split into `rgb_bg()` (Reset → white) and `rgb_fg()` (Reset → near-black).
  Regenerated `docs/assets/tui-tasks.png` and `tui-genealogy.png`
  (66 → 12,618 non-white pixels, 191x more visible content).

## [0.11.0] — 2026-12-20

### Added
- **`unchecked` cargo feature** — skip constraint validation (cycle/diamond
  checks) and incremental closure updates in `link()`/`link_weighted()` for
  faster builds (~0.55 µs/link vs ~0.7 µs/link with validation). Basic sanity
  checks (node existence, self-loop, duplicate) are always preserved.
  Closure is marked stale and rebuilt lazily on first query or via explicit
  `rebuild_closure()`. Use only with trusted, pre-validated data.

### Performance
- Cross-library benchmarks documented: build 100x slower than petgraph
  (validation cost), query 4x slower (HashMap vs Vec storage), memory
  identical (3.4 MiB). See vault note [[46]] for full analysis.
- Profiling revealed the remaining gap is HashMap storage overhead, not
  validation — structural refactor (dense index) identified as next step.

## [0.10.0] — 2026-12-20

### Added
- `lexicographical_topological_sort(key)` — topological sort with ties broken
  by a user-provided key function. Equivalent to networkx
  `lexicographical_topological_sort`. O((V+E) log V).
- `edge_weight_mut(origin, dest)` — mutable in-place access to edge weights,
  avoiding unlink/relink. Equivalent to petgraph's `edge_weight_mut`.
- `to_graphml()` — export in GraphML format (XML graph exchange standard,
  supported by Gephi, yEd, Cytoscape).
- `to_node_link_json()` — export in node-link JSON format (D3.js / networkx
  style). JSON generated manually to avoid adding a serialization dependency.

## [0.9.0] — 2026-12-20

### Added
- `topological_generations()` — nodes grouped by topological generation (layer).
  Generation 0 = roots, generation n = nodes at depth n. Equivalent to networkx
  `topological_generations` / rustworkx `layers()`. O(V+E). Useful for layered
  rendering (TUI, SVG export).
- `to_dot()` — export the graph in DOT format (Graphviz). Node labels use the
  payload's `Debug` representation, edge weights included as labels. Standard
  debug/visualization format.

### Infrastructure
- Enriched crates.io keywords: added `petgraph`, `constraints`, `graph-algorithms`.
- Updated GitHub topics: removed `french`, added `constraints`, `graph-algorithms`, `petgraph`.
- Shortened GitHub description (English primary).

## [0.8.0] — 2026-12-20

### Added
- `date` module: `DateRange` + `parse_date_flexible` — fuzzy dates GEDCOM/Grams-style
  (ABT/BEF/AFT/BET..AND/FROM..TO), opt-in helper without constraints.
- `entropy` module — H(out/in degrees) + normalized entropy + random walk entropy rate.
- `vault_import` example — import markdown vault (.md + [[wikilinks]]) into `Graph<Dag>`,
  aggregated stats + SVG export. Includes `--entropy` flag.
- Improved business demos — DFS-order SVG layout (crossing-free links), task plan demo
  (DateRooted), TUI snapshots with real glyphs.

### Fixed
- CI: migrated dev-dependency `rusttype` → `ab_glyph` (RUSTSEC-2021-0140, unmaintained crate).

### Documentation
- Added `AGENTS.md` — conventions for AI agents (push workflow, SemVer strict, branch naming).
- Added `CHANGELOG.md` / `CHANGELOG.fr.md` — this file, bilingual.
- Added `RELEASING.md` / `RELEASING.fr.md` — release process documentation.
- Added `docs/roadmap.md` / `docs/roadmap.fr.md` — project roadmap.
- Added `docs/domaines.md` / `docs/domaines.fr.md` — application domain map.
- Added `.github/ISSUE_TEMPLATE/feature_request.md` — bilingual feature request template.
- Made all documentation bilingual EN/FR — English primary, French available.
- Commented CI workflow (`.github/workflows/ci.yml`) in English.
- Updated `CONTRIBUTING.md` — early dev status, MR switch condition, MSRV, dependencies.

## [0.7.1] — 2026-12-20

### Fixed
- **Incomplete diamond detection** in `validate_new_link` (introduced in 0.7.0):
  the "common ancestor" condition missed the case where the diamond's top vertex
  is the link's origin. Found by property test (2000 random operations).
- `has_back_edge` / `has_diamond` / `topological_order` no longer panic on
  inconsistent graphs (dangling links after deserialization).

### Performance
- Link validation: 164 ns → 35.8 µs after diamond check fix
  (still ~28x better than the ~1 ms before 0.7.0). The 164 ns figure had been
  measured with the incomplete diamond check fixed above (caught by a 2000-op
  property test); the correct check costs **35.8 µs/link**.

## [0.7.0] — 2026-12-20

### Added
- `remove_node(id)` — remove a node and its incident links, **stable ids**
  (gaps preserved), plus `compact_ids()` to renumber to `0..n` on demand.
- `dag_longest_path` / `dag_longest_path_length` / `dag_longest_path_weighted` —
  DAG longest path in **O(V+E)** via topological relaxation, **negative costs allowed**.
- `rebuild_closure()` — incremental transitive closure (`desc`/`anc`) maintained lazily.

### Changed (breaking)
- `Constraints::check_link` now receives the graph **without** the tentative
  `origin -> dest` edge and must answer "would adding it violate the
  constraint?" (local reachability checks, no more clone per link). Custom
  constraint impls must adapt.

### Performance
- `validate_new_link`: ~1 ms → **164 ns** (−99.9%)
- Build + ops DAG n=1000: 665 ms → **39–57 ms**

## [0.6.0] — 2026-12-16

### Changed (breaking)
- `Graph` gains a 4th type parameter `Ix: IndexType` (default `i64`;
  existing `Graph` / `Graph<Dag>` code is unchanged, and `NodeId` is still
  exported as an alias of `i64`).
- New `index` module: `IndexType` implemented for `u16, u32, u64, usize, i16, i32, i64`.
- `Node`, `NodeData`, `LinkError`, `SubtreeDiff`, `ShortestPaths` generic over `Ix`:
  custom payloads write `impl NodeData<Ix> for MyPayload`, and
  `Constraints::check_link` takes `Ix` endpoints (e.g.
  `Graph<Multitree, Node<u32>, (), u32>`).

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
  `Multitree`/`Dag` constraints are now **purely structural**, and a link whose
  destination is named `YYYY-MM-DD` is accepted by default.
  Opt-in via `Graph<DateRooted<Multitree>>` (`DateRooted<Dag>` also works).
- `Constraints::check_link` now receives the tentative link endpoints:
  `fn check_link<N: NodeData, E>(g: &Graph<Self, N, E>, origin: NodeId, dest: NodeId) -> Result<(), LinkError>`.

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
- `Constraints::check_link` generic over `N`/`E`:
  `fn check_link<N: NodeData, E>(g: &Graph<Self, N, E>) -> Result<(), LinkError>`.
  `Graph` is now `Graph<C = Multitree, N = Node, E = ()>` — existing
  `Graph` / `Graph<Dag>` code is unchanged.

## [0.3.0] — 2026-12-15

### Changed (breaking)
- `Graph::nodes` is now private; use the read-only `nodes()` accessor.

### Added
- `#[non_exhaustive]` on `LinkError`, `Status`, `SortMode` — downstream code
  matching on them exhaustively must add a wildcard arm.
- `#[must_use]` on pure queries; `filter(impl Fn)`; `PartialEq/Eq` for `Graph`.
- `[lints]` in Cargo.toml (missing_docs, unsafe_code=forbid, clippy unwrap_used=deny).

## [0.2.0] — 2026-12-14

### Added
- `Graph<C: Constraints = Multitree>`: strict multitree by default, `Graph<Dag>`
  for general acyclic graphs.
- `lowest_common_ancestors` (plural) for any DAG; singular LCA reserved for strict.
- `random_dag` generator.

Migration note (from 0.1.0): none — `Graph` without a type parameter is still
the strict multitree; only code that named the type explicitly in a signature
needs `Graph<Multitree>`.

## [0.1.0] — 2026-12-14

### Added
- Extracted from grit-rs: strict multitree (no cycles, no diamonds).
- `model.rs` + 16 functions + `random.rs` + `date.rs` + `sort.rs`.
- First crates.io publication.

[0.19.0]: https://github.com/Ciriol/mirt/releases/tag/v0.19.0
[0.18.0]: https://github.com/Ciriol/mirt/releases/tag/v0.18.0
[0.12.0]: https://github.com/Ciriol/mirt/releases/tag/v0.12.0
[0.11.1]: https://github.com/Ciriol/mirt/releases/tag/v0.11.1
[0.11.0]: https://github.com/Ciriol/mirt/releases/tag/v0.11.0
[0.10.0]: https://github.com/Ciriol/mirt/releases/tag/v0.10.0
[0.9.0]: https://github.com/Ciriol/mirt/releases/tag/v0.9.0
[0.8.0]: https://github.com/Ciriol/mirt/releases/tag/v0.8.0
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
