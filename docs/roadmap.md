# mirt-core Roadmap

Project roadmap. Last updated: 2026-12-31
(state: v0.19.0 of 2026-12-31).

🇫🇷 [Version française](roadmap.fr.md)

## Delivered ✅

| Version | Date | Content |
|---------|------|---------|
| v0.1.0 | 2026-12-14 | Extracted from grit-rs, strict multitree, first crates.io publication |
| v0.2.0 | 2026-12-14 | Generalized constraints `Graph<C: Constraints>`, `Graph<Dag>`, plural LCA |
| v0.3.0 | 2026-12-15 | Expert review fixes: private `nodes`, `#[non_exhaustive]`, `[lints]` |
| v0.4.0 | 2026-12-15 | Generic payload `N: NodeData`, edge weights `E`, dijkstra/astar, dominators, petgraph-compat |
| v0.5.0 | 2026-12-15 | `DateRooted<C>` opt-in, default constraints purely structural |
| v0.5.1 | 2026-12-15 | Bilingual docs updated on crates.io |
| v0.5.2 | 2026-12-15 | Complete French user documentation in `docs/` |
| v0.6.0 | 2026-12-16 | Genericity `Ix: IndexType` (u16/u32/u64/…) |
| v0.7.0 | 2026-12-20 | `remove_node` + stable ids, `dag_longest_path` O((V+E) log V), incremental transitive closure |
| v0.7.1 | 2026-12-20 | Diamond detection fix, import robustness hardening |
| v0.8.0 | 2026-12-20 | `date` module (DateRange, parse_date_flexible), `entropy` module, `vault_import` example, bilingual docs, AGENTS.md |
| v0.9.0 | 2026-12-20 | `topological_generations()` (layers), `to_dot()` (Graphviz export), enriched keywords/topics |
| v0.10.0 | 2026-12-20 | `lexicographical_topological_sort()`, `edge_weight_mut()`, `to_graphml()`, `to_node_link_json()` |
| v0.11.0 | 2026-12-20 | Feature `unchecked` (fast build without validation), cross-library benchmarks documented |
| v0.11.1 | 2026-12-20 | TUI snapshot PNG fix (white-on-white `Color::Reset`), regenerated assets |
| v0.12.0 | 2026-12-20 | `phylo.rs` example (Newick parser, MRCA, hybridization detection), phylogenetics in domains |
| v0.13.0 | 2026-12-20 | `vault_health.rs` example (vault diagnostic: orphans, broken links, hubs, backlinks, constraint verdict) + shared vault parser, CI example tests + node24 actions, supply-chain (png-only image, deny.toml docs) |
| v0.14.0 | 2026-12-21 | Zero-install interactive demo (Binder notebook + Codespaces + GESIS mirror, badges top row), **security audit lots A+B** — 11 code-scanning alerts fixed (meld conflict ids, `node_bound` stable ids, `has_back_edge` disconnected cycles, Kahn traversals termination, cycle-safe `height`, panic-free hashing/`compact_ids`/`backprop`/`sort_children`, orphan-weight filtering + bounded path reconstruction), first external contribution (PR #8), release tooling (git-cliff, release-plz dry-run), PR workflow in effect |
| v0.14.1 | 2026-12-21 | **Security audit lot C** — XML escaping in `to_graphml` (alert #4), polynomial `transitive_reduction` (alert #6, also ~28% faster), alert #5 dismissed as false positive, issue #15 closed; **perf follow-ups** (PR #16/#19) recovering the guard overhead — every benchmark back at or below the v0.13.0 baseline, `dag_longest_path_weighted` 63% faster than pre-fixes; `docs/benchmarks.md` (+fr) |
| v0.15.0 | 2026-12-21 | **Whole-graph validation, declarative builder, atomic transactions** — integration plan from the Radiate analysis (PR #20–#23): `validate_global()` + `GlobalConstraints` + structured `ValidationError` with witnesses (PR #21), `GraphBuilder` fail-closed batch construction with op-indexed errors, references before declaration (PR #22), `Graph::transaction()` clone-on-write MVP + `duplicate_subtree`/`meld` migrations + `try_compact_ids()` strict variant (PR #23); phase-0 closure characterization, dormant-closure decision, deterministic cycle witnesses (PR #20); baselines documented in `docs/benchmarks.md` (+fr) |
| v0.16.0 | 2026-12-21 | **IP network analysis demo + graph analysis functions** — CIDR prefix-tree demo `examples/cidr_lpm.rs` + data helpers (`FromStr`, subnet anatomy, `subnets()`, `summarize()`) (PR #30–#32, #35), **betweenness centrality** (Brandes O(V·E), module `centrality`, PR #34/#35), **modularity score** (module `community`, PR #35), library-comparison « remaining gaps » section in roadmaps (PR #33) |
| v0.17.0 | 2026-12-25 | **jgrapht-rs-inspired plan phases 1–5 + import router** — `centrality` module (closeness/harmonic/degree, #38), `structure` module (k-core, clustering, transitivity, #39), community detection (label propagation + Louvain, #40), enumeration & transformations (`count_paths`, `all_topological_sorts`, `is_antichain`, `contract_nodes`, `union`, #41), readers (node-link JSON PR #50, GraphML PR #53, #42), Dilworth pair `max_antichain`/`min_chain_cover` (PR #54), `intersection`/`difference` (PR #55), constraint classifier + auto-dispatched readers + fully routed imports to petgraph (PR #56/#57, **closes #7**), petgraph-compat visitor traits (PR #43/#44); **`time` opt-in behind `dates` feature — BREAKING, default tree 21→17 crates** (PR #52); TUI glyph rendering ab_glyph→skrifa, RUSTSEC-2026-0192 resolved (PR #59, closes #4); cargo-deny strict allow-list + criterion pin documented (PR #58, closes #3/#5) |
| v0.18.0 | 2026-12-31 | **Exact canonical form + WL fingerprint rename (BREAKING)** — `CanonicalForm` / `canonical_form*` / `canonical_hash*` (returning `Result`) via individualization-refinement with isomorphism-invariant reductions (weakly-connected-component decomposition, smallest target cell, proven transposition pruning), work-based budget (`DEFAULT_CANONICAL_WORK_LIMIT`) + 2048-node cap (`MAX_CANONICAL_NODES`) — PR #173; `canonical_hash*` renamed `wl_fingerprint*` (PR #173, supersedes doc-only #172); atomic `Graph::update_payload` + `PayloadUpdateError`, `get_mut` deprecated (PR #161); `Graph::deserialize_validated` (PR #171); A4 `model.rs` split into `src/model/` (PR #168); 51-bench criterion series + baseline (PR #169/#170); import/validation hardening (PR #140/#144), centrality dangling-ids fix (PR #145), independent math oracles (PR #142), claims-verification docs pass (PR #153), bidirectional-WL fingerprint (PR #147) |
| v0.19.0 | 2026-12-31 | **Payload-update API hardening + serde duplicate-id fix + canonical oracle expansion** — `Graph::update_payload(id, deep_clone, update)` makes the independent deep-copy precondition explicit and drops the `N: Clone` bound (BREAKING pre-1.0, PR #176); serde wire deserialization now refuses duplicate node ids immediately for both `Deserialize` and `deserialize_validated` (PR #175); exact canonical-form oracle expanded to exhaustive 4-node graphs, seeded 5/6-node graphs, renumberings and multi-component fixtures (PR #177) |

Dates above are local publication dates (CET, UTC+1) — crates.io displays UTC
dates, which shift versions published around midnight (e.g. v0.3.0, v0.6.0).

## Planned Next Steps 📋

### Short term (v0.19.x)
- [x] **Chantier A3 — payload API preserving the closure** (vault note 126,
      arbitrated 2026-12-30): `update_payload` public API replacing the
      low-level `get_mut` (payload edits must not invalidate the incremental
      closure; `get_mut` deprecated at A3 delivery, non-breaking).
      Perf debt status (lot `a2-verify` + alternating-protocol re-measurement,
      2026-12-30, vault note 126 suite 18.15): the **validation** debt was
      real and is **treated in A3-1 (PR #152)** — `check_invariants`
      **−18 to −23 %**, `try_undirected` **−13 to −15 %** (alternating
      protocol, constant across rounds). The **algo** debts
      (`transitive_reduction`, `canonical_hash`) did **not reproduce** under
      the alternating protocol (trees swap between rounds — single-pass
      cross-time comparisons were noise) → **A3-2 closed without code
      change**; `canonical_hash_fast` ~+4-5 % borderline (noise band).
      Lesson recorded: perf claims only in alternating protocol (A/B/A/B same
      session). A2 gains banked: exporters to_json/graphml/dot (serde v2).
      **Delivered 2026-12-31** (chantier A3 closed, arbitrages 5/5 delivered):
      A3-1 perf validation merged in **PR #152** (`check_invariants`
      −18 to −23 %, `try_undirected` −13 to −15 %, alternating protocol);
      A3-2 closed without code (algo debts not reproduced); A3-3 merged in
      **PR #154** — `Graph::update_payload(id, f)` preserves the incremental
      closure (fail-closed on unknown id) and `get_mut` is deprecated
      non-breaking (`#[deprecated(since = "0.18.0")]`); intra-run benchmark
      (edit + `validate_new_link`, two identical n=600 graphs, same session):
      **385.65 µs → 42.38 µs, ~9.1× faster (−89 %)** for the
      closure-preserving API. **Hardening delivered in PR #161** (merged
      2026-12-31): candidate-based
      atomic identity/global validation with strict rollback and
      `PayloadUpdateError`; fresh built-in fast path, full validation for
      stale closures and external constraints. Updated intra-run benchmark:
      **192.79 µs → 21.458 µs, ~9.0× faster (−88.9 %)**.
      **API revision (v0.19.0):** `Graph::update_payload(id, deep_clone, f)`
      now requires an explicit independent deep-copy callback and no longer
      assumes that `N: Clone` is deep; this supersedes the implicit-clone
      contract above and is a breaking pre-1.0 change.
- [ ] Stabilize public API in preparation for v1.0
- [ ] Full security audit before v1.0 — **lots A, B and C resolved**
      (v0.14.0 + PR #18): 11 alerts fixed in lots A+B; alert #4 (XML
      injection in `to_graphml`) and alert #6 (exponential
      `transitive_reduction`, now polynomial and ~28% faster) fixed in
      lot C; alert #5 (`to_dot`) dismissed as false positive; issue #15
      (validating Deserialize) closed as not planned — design decision to
      re-arbitrate before v1.0 if needed
- [x] Milestone v1 quick wins (GitHub issues) — *closed in v0.17.0:
      strict deny.toml allow-list + documented criterion pin (PR #58,
      #3/#5 closed); ab_glyph → skrifa migration, RUSTSEC-2026-0192
      resolved (PR #59, #4 closed)*
- [ ] Add import examples for target domains (see below)

### Before public outreach (emails drafted, nothing sent yet)
- [ ] Deep performance research of the whole chain (build → validation →
      query → export, including in the Binder environment)
- [ ] Connectable demo datasets, bounded in size/complexity (decided
      2026-12-20 — see vault note 60)

### Medium term (v0.17+ → v1.0)
- [ ] **v1.0.0** when the API is deemed stable — strict SemVer from there,
      after the security audit
- [ ] Continuous integration with grit-rs (backward-compatible re-export)
- [ ] Complete benchmark suite vs petgraph/daggy/rustworkx (cross-library
      build/query benchmarks done in v0.10/v0.11 era — extend to more
      operations)
- [ ] KM Phase 2 (tags, local graph view, unlinked mentions) — issue #6
- [x] Generalized import router (detect & dispatch) — issue #7. *Complete:
      `Graph::classify_constraints` + `auto_from_*` (Multitree/Dag
      dispatch) + `routed_from_*` (cyclic data routed to petgraph,
      feature `petgraph-compat`)*
- [ ] Python bindings (PyO3/maturin): cost analyzed 2026-12-20, deferred —
      revisit after v1.0

### Library comparison — remaining gaps (audit 2026-12-21)

Cross-checked mirt master (106 public fns) against petgraph 0.8 (verified in
the cargo registry), networkx 3.x, igraph and rustworkx. 11 mechanisms from
the 2026-12-20 audit are now delivered (`remove_node`, `dag_longest_path`,
`topological_generations`, transitive closure, lexicographical topo sort,
`edge_weight_mut`, DOT/GraphML/JSON exports…). Remaining gaps, by priority:

- [x] **Betweenness centrality** (Brandes O(V·E)) — top gap vs networkx/
      igraph; petgraph lacks it too → differentiating. Serves KM (hubs) and
      IP networks (bottlenecks). *Done: module `centrality`
      (`betweenness_centrality` + `_normalized`, property-tested vs naive)*
- [x] **Community detection** (Louvain) — networkx/igraph flagship; KM
      Phase 2 prospectives. *Part 1 done: `modularity` score (module
      `community`, undirected projection); Louvain itself planned* —
      issue #40, planned milestone v0.19.0 — delivered early in v0.17.0.
      *Done: `label_propagation_communities`
      (Raghavan 2007) + `louvain_communities` (Blondel 2008, local moving +
      aggregation on the shared undirected projection), deterministic given
      a seed, partitions compatible with `modularity`; verified on the
      two-triangles optimum (Q = 5/14) and property-tested*
- [x] **Document the `petgraph-compat` surface** — *done 2026-12-22,
      tightened 2026-12-26: [docs/petgraph-compat.md](petgraph-compat.md)
      (+ FR), verified by compile **and run** against petgraph 0.8.3. Direct
      `&Graph` claims cover directed algorithms (toposort, SCC, reachability,
      dominators, shortest paths, DOT export…); undirected algorithms use the
      validated view below. Max flow, VF2 isomorphism etc. still need
      additional trait impls (`NodeCompactIndexable`, `GetAdjacencyMatrix`,
      edge-index machinery) — the previous « every petgraph algorithm » claim
      was inaccurate and has been corrected (module rustdoc, Cargo.toml,
      READMEs)*
- [x] **Iterator determinism + checked-feature CI matrix (MR 1–2,
      2026-12-26)** — *canonical sorted order on `petgraph-compat`
      iterators (PR #62: `greedy_matching` flake fixed, 100/100
      repetitions; measured cost +~9-10% on the compat path only, native
      path unchanged — see benchmarks.md); `test / checked features` CI
      job + anti-zero-test guard + required check on the « Main Protected »
      ruleset (PR #63: the cfg-gated io/graphml/model/petgraph_compat/
      undirected suites finally run in CI)*
- [x] **Fail-closed undirected petgraph view** — *added 2026-12-26
      (Unreleased): `Graph::try_undirected()` + `UndirectedError`, backed by
      `UndirectedAdaptor`; compact ids `0..n`, coherent adjacency/weights and
      simple-graph validation before algorithms; differential tests against
      native `Undirected` references (all 64 four-node graphs, seeded 5/6-node
      cases) and a Criterion validation benchmark. `Graph::try_undirected_compacted()`
      (Unreleased) covers holed ids via a compacted copy plus bidirectional id
      maps; the custom zero-copy view for holed ids remains deferred to a
      pre-1.0 re-arbitration.*
- [x] **Public raw classifier and mapped owned conversions** — *delivered
      (Unreleased, merged on master): `classify_raw_structure`
      (`src/model.rs`, exported from the crate root), plus `from_petgraph` /
      `to_petgraph` / `project_petgraph` with `IdMap` (`src/conversion.rs`),
      fail-closed construction, preserved weights and crossing-edge reporting;
      tests in `tests/raw_classifier.rs` and `tests/conversion.rs`.
      `petgraph::StableGraph` and native multi-edges remain out of scope.*
- [x] **Closeness / harmonic centrality** — complements the delivered
      betweenness; issue #38, milestone v0.17.0. *Done: `closeness_centrality`
      (Wasserman–Faust improved scaling), `harmonic_centrality`,
      `degree_centrality` + `in_`/`out_degree_centrality`, incoming
      semantics, property-tested vs naive all-pairs; eigenvector
      deliberately skipped (nilpotent DAG adjacency)*
- [x] k-core / degeneracy + clustering coefficient — small, classic —
      issue #39, planned milestone v0.18.0 — delivered early in v0.17.0.
      *Done: shared undirected-projection
      helper (`src/projection.rs`, also refactors `community::modularity`),
      new module `structure` with `core_number` (min-degree elimination +
      lazy heap), `degeneracy`, `clustering_coefficient`, `transitivity`;
      property-tested vs naive pruning / triple enumeration*
- [x] Enumeration & transformations (`count_paths`, `all_topological_sorts`
      with configurable limit, antichains, `contract_nodes`, set union) —
      issue #41, planned milestone v0.20.0 — delivered early in v0.17.0.
      *Done: `count_paths` (DP O((V+E) log V) including the topological sort,
      saturating), `all_topological_sorts(limit)` (backtracking Kahn +
      mandatory `LimitExceeded` guard), `is_antichain`, **`max_antichain` +
      `min_chain_cover` (Dilworth via max bipartite matching + König
      reconstruction, property-tested vs brute force)**, `contract_nodes`
      (atomic clone-on-write, constraint-validated, self-loops dropped,
      duplicates skipped), `union` (disjoint, fail-closed), **`intersection`
      + `difference` (networkx semantics, property-tested)** — *A7 complete*
- [x] Readers — *node-link JSON done (feature `node-link-json`, module
      `io`, fail-closed validated import);* **GraphML done** (feature
      `graphml`, optional `quick-xml` dependency per maintainer policy) —
      issue #42, planned milestone v0.21.0 — delivered early in v0.17.0
- [ ] Structural, only on real need: multi-edges (petgraph `Graph` supports
      them, mirt does not), no_std/rayon, GraphMap payload keys, layouts

**jgrapht-rs** (added 2026-12-22): the official Rust port of JGraphT
(crate `jgrapht` 1.0.2 + `jgrapht-io`, by d-michail, created 2026-10) covers
most of the algorithmic gaps above (centralities, k-core, clustering, label
propagation, modularity, LCA, transitive closure, readers) but none of
mirt's core differentiators (strict multitree anti-diamond constraint,
`Graph<C: Constraints>`, `DateRooted`, date/entropy modules, transactions).
License EPL-2.0/LGPL-2.1 (vs MIT) and young adoption (~300 downloads, 2
stars) make it a complement and a source of inspiration for roadmap
priorities — not a dependency. The integration plan is tracked as milestones
v0.17.0–v0.21.0 (issues #37–#42).

Out of perimeter by design (import router → petgraph for cyclic data):
SCC/condensation/feedback-arc-set on cyclic graphs. The new owned conversion
and projection helpers do not change this delegation: they move graphs and
derive validated views, but do not implement SCC or condensation themselves.

### Target import domains (research 2026-12-20, updated 2026-12-20 evening)

By implementation ease:

1. **Markdown vault** (clin/Obsidian/Logseq) → `Dag` of `[[...]]` links — *done: `vault_import` + `vault_health` examples*
2. **Newick** (phylogenetic trees) → `Dag` with hybridization — *done: `phylo` example (v0.12.0)*
3. **Taskwarrior JSON** → tasks with native dependencies — *planned*
4. **Gramps** `.gramps` XML / `.gpkg` SQLite → genealogical `Dag` — *PoC validated, example planned*
5. **schema.org JSON-LD** (curricula) → prerequisite `Dag` + `dag_longest_path` — *planned*
6. **GEDCOM 7.0** → genealogical interop standard — *planned*

See `docs/domaines.md` for the complete domain map.

## Guiding Principles

- **General-purpose library**: mirt-core contains no business logic.
  Domain rules go in opt-in combinators (`DateRooted<C>`).
- **Purely structural constraints**: `Multitree` (strict) and `Dag` are the
  only base constraints. Everything else is composition.
- **Performance**: every algorithm must be benchmarked against petgraph/daggy/rustworkx.
- **Scientific documentation**: algorithms cite their sources (CHI'94,
  Cormen, Cooper-Harvey-Kennedy, etc.).
- **Zero unsafe**: `unsafe_code = "forbid"` in lints.
