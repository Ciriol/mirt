# Benchmarks

> 🇫🇷 [Version française](benchmarks.fr.md)

Inline micro-benchmarks live in `benches/bench.rs` (Criterion,
`cargo bench --bench bench`). Cross-library wall-clock history (hyperfine,
version-by-version) is on the wiki:
[Benchmarks](https://github.com/Ciriol/mirt/wiki/Benchmarks) — the
reproducible harness behind those comparisons lives in
[`examples/crosslib/`](../examples/crosslib/README.md) (same graph, same
workloads, functional checksums verified across libraries; method and
caveats documented in its README).

This page documents the **performance impact of the security-audit fixes**
(lots A + B, released in v0.14.0) and the **follow-up optimization** (PR #16,
merged 2026-12-21).

> **API note (Unreleased):** historical tables use the former
> `canonical_hash*` names; their current WL equivalents are
> `wl_fingerprint*`. The new budgeted `canonical_form` / `canonical_hash`
> canonization is not covered by these WL measurements and has exponential
> worst-case complexity.

## Method

- Criterion baseline saved on tag **v0.13.0** (`--save-baseline v0130`), then
  master measured against it (`--baseline v0130`), **2 runs per version** to
  qualify machine drift.
- Reduced flags for quick comparisons:
  `--warm-up-time 1 --measurement-time 2 --sample-size 30`.
- Same machine as the wiki page (Intel Core i7-4510U @ 2.00 GHz, 4 logical
  cores, 7.7 GiB RAM, Arch Linux, rustc 1.99.0).
- ⚠️ **Noisy machine**: drift between two identical runs reaches **±15 %**
  (e.g. `clone graph`, untouched code). Deltas **< ~10 % are not reliable**;
  only large, reproducible deltas are reported below. Absolute times depend on
  this hardware — ratios are what matter.

## Impact of the security fixes (v0.13.0 → v0.14.0, lots A + B)

The guards added by the audit fixes (PR #10, #11) cost measurable constant
factors on the hot paths they touch — the expected price of robustness on
incoherent (deserialized-without-validation) inputs.

### Regressions (reproducible, ≫ drift)

| Benchmark | v0.13.0 | v0.14.0 (lot B) | Δ | Cause |
|---|---|---|---|---|
| `dag_longest_path_weighted` (n=500) | 594 µs | 1279 µs | **+115 %** | O(E) HashSet of real links built to filter orphan weights (fix #9) |
| `dag_longest_path` / `length` / global (n=500) | 220–690 µs | +25–31 % | **+25–31 %** | per-edge dangling guard + bounded reconstruction (fix #9) |
| `depth` (n=1000) | 353 µs | 446 µs | **+26 %** | done-set HashSet per node (fix #2) |
| `canonical_hash_fast` (n=1000) | 543 µs | 673 µs | **+24 %** | heavier `topological_order` + `filter_map` (fix #7) |
| `topological_generations` (n=1000) | 959 µs | 1084 µs | +13 % | done-set (fix #2) |
| `canonical_hash` (n=1000) | 260 ms | 291 ms | +12 % | `filter_map` per WL round (fix #7) |
| `dfs_sequence_hash` (n=1000) | 1281 µs | 1431 µs | +12 % | `get()`-based access (fix #7) |
| `lexicographical_topological_sort` | 538–662 µs | +10–16 % | done-set + cycle-node append (fix #2) |

### Improvements

| Benchmark | v0.13.0 | v0.14.0 | Δ | Cause |
|---|---|---|---|---|
| `check_invariants` (n=1000) | 3052 µs | 1992 µs | **-35 %** | iterative rewrite of `has_back_edge` (lot A, #3) |
| `meld` (n=100 + n=100) | 1251 µs | 547–851 µs | **-32…-56 %** | conflict handling rewrite (lot A, #13); magnitude uncertain (unstable bench on this machine) |

### Unaffected (~0 %)

`validate_new_link` (~35 µs/link), `paths_between`, `lowest_common_ancestor(s)`,
`is_ancestor`, `remove_node`, exports (`to_dot`, `to_graphml`,
`to_node_link_json`), `random_*` generators.

## Follow-up optimization (PR #16, merged 2026-12-21)

Recovers most of the guard overhead **without weakening any guarantee** — all
15 lot B regression tests still pass.

| Benchmark | v0.13.0 | lot B | PR #16 | vs lot B | vs v0.13.0 |
|---|---|---|---|---|---|
| `dag_longest_path_weighted` | 594 µs | 1279 µs | **~258 µs** | **-80 %** | **-57 %** (faster than before the fixes!) |
| `dag_longest_path_length` | 222 µs | 290 µs | 269 µs | -7 % | +21 % |
| `dag_longest_path` (unit cost) | 220 µs | 274 µs | 267 µs | -3 % | +21 % |
| `dag_longest_path` global | 690 µs | 872 µs | 847 µs | -3 % | +23 % |
| `canonical_hash_fast` | 543 µs | 673 µs | 647 µs | -4 % | +19 % |
| `lexicographical_topological_sort` by id | 538 µs | 623 µs | 591 µs | -5 % | +10 % |
| `topological_generations` | 959 µs | 1084 µs | 1047 µs | -3 % | +9 % |
| `dfs_sequence_hash` | 1281 µs | 1431 µs | 1356 µs | -5 % | +6 % |
| `depth` | 353 µs | 446 µs | 452 µs | = | +28 % (not addressed) |
| `check_invariants` | 3052 µs | 1992 µs | 1957 µs | = | **-36 %** (lot A gain kept) |

What changed in PR #16:

1. **`dag_longest_path_weighted`**: dropped the O(E) HashSet of real links.
   The relaxation now walks the **real links** in topological order with one
   weight lookup per link — orphan weight entries are ignored *by
   construction* (fix #9 preserved identically). Even faster than the
   pre-fix version, which grouped weights into a HashMap of Vecs (allocations).
2. **Path reconstruction** (`dag_longest_path` + weighted): visited-HashSet
   replaced by a **step counter capped at `order.len()`** — a simple path
   cannot exceed the node count, so termination on a predecessor cycle is
   guaranteed with no allocation. On incoherent graphs the walk may include a
   repeated node instead of stopping at the first repeat (still bounded);
   valid graphs unchanged.
3. **`topological_order` / `lexicographical_topological_sort`**: the cycle-node
   append is **skipped entirely** when Kahn already emitted every node (valid
   graphs) — avoids the O(V) rest scan and the key computations.

## Update 2026-12-21 — follow-up optimization PR #19 (both tracks)

Two further optimizations recovered the remaining guard overhead, still
without weakening any guarantee (all 15 lot B regression tests pass):

1. **Kahn done-set removal** (`perf(model)`): the indeg map itself carries
   the traversal state — a node is removed when queued, so no separate
   `done` HashSet is needed and the cycle-node rest-append reads the map
   directly. Termination on incoherent graphs is preserved.
2. **End-selection phantom filter** (`perf(shortest_path)`): the per-edge
   dangling guard in `dag_longest_path`/`length` is replaced by an O(V)
   filter at end selection (predecessor values are always real nodes, so
   chains from a real end stay real).

| Benchmark | v0.13.0 | after lot B | after PR #16 | after PR #19 | vs v0.13.0 |
|---|---|---|---|---|---|
| `depth` | 353 µs | 447 µs | 452 µs | 362 µs | **+2.6 %** |
| `canonical_hash_fast` | 543 µs | 644 µs | 550 µs | 550 µs | **+1.1 %** |
| `canonical_hash` | 260 ms | 290 ms | 273 ms | 273 ms | +4.7 % |
| `dfs_sequence_hash` | 1281 µs | 1363 µs | 1313 µs | 1313 µs | +2.6 % |
| `lexicographical` by id / name | 538/662 µs | 608/716 µs | 570/670 µs | 570/670 µs | +1..6 % |
| `topological_generations` | 959 µs | 1055 µs | 1042 µs | ~1000 µs | +4..9 % (noise band) |
| `dag_longest_path` unit cost | 220 µs | 260 µs | 214 µs | ~212–220 µs | **-3..0 %** |
| `dag_longest_path` global | 690 µs | 837 µs | 812 µs | ~652–680 µs | **-2..-6 %** |
| `dag_longest_path_length` | 222 µs | 261 µs | 230 µs | ~216–230 µs | -2..+4 % (noise) |
| `dag_longest_path_weighted` | 594 µs | 263 µs | 222 µs | ~220 µs | **-63 %** |

Bottom line: after PR #19 every benchmark is **at or below the pre-fixes
v0.13.0 baseline** (within the ±5 % noise band of this machine), except
`dag_longest_path_weighted` which is **63 % faster** than before any fix.

## Known remaining overhead (historical — addressed by PR #19)

- **Done-set in the Kahn traversals** (`depth` +26 % vs v0.13.0) — the
  termination guarantee on incoherent graphs.
- **Per-edge dangling guard** in `dag_longest_path` / `dag_longest_path_length`
  (+21 % vs v0.13.0) — possible track: filter phantom endpoints at `end`
  selection (O(V) lookups) instead of per edge (O(E)); predecessor chains from
  a real `end` only contain real nodes, so the relaxation itself could skip
  the per-edge check.

## Reproducing

```bash
# baseline on the old tag
git checkout v0.13.0
cargo bench --bench bench -- --save-baseline v0130 \
  --warm-up-time 1 --measurement-time 2 --sample-size 30

# compare a newer revision against it
git checkout master
cargo bench --bench bench -- --baseline v0130 \
  --warm-up-time 1 --measurement-time 2 --sample-size 30
```

Criterion stores per-benchmark estimates in `target/criterion/<bench>/new/estimates.json`
and `<baseline>/estimates.json` — compare the `mean.point_estimate` fields
(e.g. with `jq`).

## Closure policy baseline (phase 0, 2026-12-21)

Characterization baseline for the incremental transitive closure
(`desc`/`anc`/`closure_valid`), measured on branch
`test/closure-characterization` before the builder / global-validation work
(vault note 68). Benches: `cargo bench -- closure` (prefix `closure:` in
`benches/bench.rs`), default features vs `--features unchecked`.
Same noisy machine as above — only large ratios are meaningful.

| Benchmark (n=1000 DAG) | default (checked) | `--features unchecked` |
|---|---|---|
| build link-by-link, forward order | 888 µs | 806 µs |
| build link-by-link, **reverse order** | **82 ms** | 854 µs |
| `try_rebuild_closure()` (random DAG p=0.03) | 176 ms | 179 ms |
| `validate_new_link`, dormant closure | 22.8 µs | 23.1 µs |
| `validate_new_link`, fresh closure | **119 ns** | 117 ns |
| `is_ancestor`, dormant vs fresh closure | 23.1 µs vs 23.0 µs | 22.7 µs vs 23.0 µs |

Findings:

- **The closure's only consumer is link validation** (`Constraints::check_link`
  via `reaches()`); public queries such as `is_ancestor` always use on-the-fly
  BFS (`reachable()`) and do **not** benefit from a fresh closure (identical
  timings above).
- A fresh closure makes `validate_new_link` **~190x faster** (22.8 µs → 119 ns)
  on a deep reachability check.
- The checked build cost is **extremely order-dependent**: ~0.9 ms forward
  (the destination's forward subgraph does not exist yet, so validation BFS is
  trivial) vs **82 ms in reverse order** (~92x). The `unchecked` feature erases
  the difference (806 vs 854 µs) — its "~100x faster build" claim only
  materializes for deep-validation orders.
- `try_rebuild_closure()` on a dense-ish n=1000 DAG (p=0.03, ~15k edges) costs
  **~176 ms** (O(V·(V+E))) — a future `GraphBuilder` doing one rebuild at
  `build()` must budget for it.
- Decision (phase 0): `Graph::default()` **keeps `closure_valid = false`**
  (dormant closure); the incremental path stays opt-in via an explicit
  `try_rebuild_closure()` call (P0 MR 2: now includes the fail-closed
  `validate_global` pass — see the A/B note below).

### A/B note — P0 MR 2 (2026-12-27, `agent/fix-p0-closure-integrity`)

Targeted A/B on master `d59effa` vs the MR 2 branch (Criterion, same target
dir, `--sample-size 10 --warm-up-time 1 --measurement-time 2`, shared
machine — **small samples, noise-dominated for µs-scale benches**):

| Bench | master | MR 2 | delta |
|---|---|---|---|
| `closure: rebuild_closure` → `try_rebuild_closure` (n=1000 DAG) | 176.0 ms | 188.1 ms | **+6.9 %** (expected: the fail-closed `validate_global` pass is now included) |
| `closure: build link-by-link` (n=1000) | 890.6 µs | 965.8 µs | +9.5 % (noise-scale, see below) |
| `closure: build link-by-link, reverse order` | 82.3 ms | 83.9 ms | +1.9 % (noise-scale) |
| `closure: validate_new_link`, dormant / fresh | 21.7 µs / 115.6 ns | 22.6 µs / 118.6 ns | +5.0 % / +2.7 % (noise-scale) |
| `closure: is_ancestor`, dormant / fresh | 21.6 µs / 22.5 µs | 22.6 µs / 22.7 µs | +3.4 % / +0.7 % (fresh: p=0.51, not significant) |
| `meld (n=100 + n=100)` | 18.5 ms | 17.9 ms | −4.0 % (noise: MR 2 does not touch the meld path) |

Reading: the **only structural, expected regression is the closure rebuild**
(+~7 %), which now budgets the fail-closed `validate_global` pass — the price
of never marking an incoherent graph fresh. The `add_node`/`get_mut`
invalidation itself is a single bool store per call (no measurable cost when
the closure is already dormant); its real cost is *by design*: after
invalidating a fresh closure, subsequent operations fall back to on-the-fly
BFS until the next explicit `try_rebuild_closure()`. All other deltas
(≤ ~10 % on µs-scale benches, and the meld « improvement ») are within
shared-machine noise at this sample size — re-measure on a dedicated runner
before drawing performance conclusions.

### A/B note — atomic A3-3 `update_payload` (2026-12-31, `agent/fix-update-payload-atomic`)

Intra-run comparison on the atomic, globally validated implementation based
on `14d8075` (Criterion defaults: 3 s warm-up, 5 s measurement, 100 samples;
`cargo bench --bench bench -- payload_update`). Two identical n=600 graphs
were built from the same seed with a freshly rebuilt closure each. Every
iteration edits one node's payload (rotating ids) then calls
`validate_new_link` on a fixed valid pair:

| Bench (intra-run) | time (mean) |
|---|---|
| `get_mut` edit + `validate_new_link` (closure **invalidated** → dormant BFS path) | **192.79 µs** [192.32 – 193.32] |
| `update_payload` edit + `validate_new_link` (closure **preserved** → O(1) lookups) | **21.458 µs** [21.430 – 21.490] |

Reading: on the built-in `Multitree` fast path with a fresh closure, the
atomic candidate update makes the edit-then-validate workflow **~9.0× faster
(−88.9 %)**. Both sides ran back-to-back in the same session; outliers were
present on both sides (shared machine), but the ratio is far above noise
scale. This measurement supersedes the pre-atomic 2026-12-30 note. It does
**not** represent stale closures or external constraint sets: those retain
full `validate_global` validation by default.

## GraphBuilder baseline (phase 2, 2026-12-21)

Benchmarks for the declarative `GraphBuilder` (branch `feat/graph-builder`):
the same source data (random DAG n=1000 p=0.03, ~15k edges, extracted once)
through every construction path. Benches: `cargo bench --bench bench -- builder`
(prefix `builder:` in `benches/bench.rs`), default features vs
`--features unchecked`. Same noisy machine as above — only large ratios are
meaningful.

| Benchmark (n=1000) | default (checked) | `--features unchecked` |
|---|---|---|
| link-by-link, forward order | 5.6 ms | 4.1 ms |
| link-by-link, **reverse order** | **856 ms** | 4.1 ms |
| `GraphBuilder::build` (deferred closure) | 14.9 ms | 14.3 ms |
| `GraphBuilder::build_with_closure` | 194 ms | 200 ms |
| `GraphBuilder::build`, multitree | 4.8 ms | skipped* |
| `GraphBuilder::build`, chain | 1.8 ms | 1.9 ms |
| `GraphBuilder::build`, star | 1.9 ms | 1.9 ms |
| `GraphBuilder::build`, weighted | 15.0 ms | 14.5 ms |
| `validate_new_link` after deferred build | 22.8 µs | 22.8 µs |
| `validate_new_link` after eager build | **119 ns** | 115 ns |

\* Under `unchecked` the `random_multitree` generator itself skips link
validation and emits diamonds — the builder rightly rejects them (fail-closed
observed while benchmarking), so that bench is gated on `not(unchecked)`.

Findings:

- **The builder is order-independent** (~14-15 ms on the dense DAG) while
  checked link-by-link swings from 5.6 ms (forward) to **856 ms** (reverse,
  ~153x — the phase-0 order sensitivity). On validation-heavy orders the
  builder wins by **~57x**; on forward orders (where per-link validation is
  trivial) link-by-link stays ~2.7x faster. That cost is assumed and
  documented; link-by-link remains the default path.
- `build_with_closure` ≈ builder + one `try_rebuild_closure()` (~176 ms,
  phase-0 baseline) — the opt-in price for O(1) link checks.
- `validate_new_link` on an eager-closure graph is **~190x faster** than on a
  deferred one (22.8 µs → 119 ns), consistent with phase 0: the closure's
  only consumer is link validation.
- Functional benefits independent of raw speed: fail-closed (no invalid graph
  is ever returned), references before declaration, immediate duplicate-id
  refusal, structured errors carrying the offending operation index.

## Transaction baseline (phase 3, 2026-12-21)

Clone-on-write MVP overhead (`Graph::transaction`), chain n=1000, 100
validated skip links. Benches: `cargo bench --bench bench -- transaction`
(prefix `transaction:` in `benches/bench.rs`). Same noisy machine — small
deltas are indicative only.

| Benchmark (chain n=1000) | time |
|---|---|
| direct 100 links (pre-existing graph) | 9.4 ms |
| transaction: 100 links + commit | 9.6 ms (+~2 %) |
| transaction: commit only (pure clone cost) | 257 µs |

Findings:

- The MVP clone cost is ~257 µs at n=1000; over 100 validated links the
  transaction adds ~2 % over direct execution — cost assumed and documented.
  The optimized in-place journal stays **reported** (plan phase 3) until
  measurements justify its complexity.
- `meld` migrated to the transaction: behavior preserved (existing suite
  green); no reliable perf delta on this noisy machine (runs swing
  0.5–1.9 ms both before and after the migration).
- `duplicate_subtree` migrated: a mid-write failure (graft link rejected by
  `DateRooted` on a date-named copy) now leaves the graph strictly unchanged
  — regression test added (it would have failed before the migration).
- `try_compact_ids()` added: strict variant refusing incoherent input
  (dangling references, weights with unknown endpoints) instead of silently
  dropping them; `compact_ids` unchanged for compatibility.

## Undirected view validation (MR 3, 2026-12-26)

Cost of `Graph::try_undirected()` on compact `Dag` graphs built with
`GraphBuilder`: a chain plus forward skip-10 links, `u64` weights. Command:
`cargo bench --bench undirected --features petgraph-compat -- --quick`
(Criterion quick mode, same noisy machine — indicative, not a performance
gate).

| Nodes | Directed edges | Validation time (median) |
|---:|---:|---:|
| 100 | 189 | ~94 µs |
| 1 000 | 1 989 | ~1.24 ms |
| 5 000 | 9 989 | ~6.91 ms |

The implementation sorts ids/edges for deterministic witnesses and checks
coherence plus normalized undirected pairs: expected **O(V log V + E log E)**
time and O(V + E) temporary memory. Compactness is checked before any
node-indexed allocation, so invalid large ids never cause O(max_id) memory
use. The benchmark source is `benches/undirected.rs`.

## Post-MR 1–4 round (2026-12-26) — measured impact of the session's additions

Round measuring the impact of the four `petgraph-compat` reliability MRs
merged on 2026-12-26 (PR #62–#65, Unreleased) on master `32fdb31`.
Session harness rebuilt with the same xorshift64 seed=42 generator as
`examples/crosslib/` — **bit-identical graph** everywhere: n=1000,
p=0.003 → **1483 edges**, weights [0,100); Python generator replicated
exactly (1483 edges verified both sides). Protocol: build + 30 reps
(toposort + dijkstra from 0), hyperfine `-N -w 3 -r 15/30`, release
binaries, JSON exports filtered with jq. Consistent oracles across libs
(toposort 1000 nodes, dijkstra 22 reachable — rustworkx 21 = source
excluded, API convention). Noisy shared machine; rustworkx 0.18.1 /
networkx 3.7 (same versions as previous rounds).

⚠️ Caveats: protocol differs from the v0.10/v0.15 rounds (no export in the
workload) → compare **absolute costs** between rounds, not just ratios;
Python figures include interpreter startup; the pre/post-MR1 A/B is the
only strict same-protocol comparison. Full detail and raw exports:
[wiki — Benchmarks](https://github.com/Ciriol/mirt/wiki/Benchmarks)
(post-MR 1–4 section).

### A/B isolating the additions (30 runs, same binary)

| path | pre-MR1 (`4c308fd`) | current (`32fdb31`) | delta |
|---|---|---|---|
| petgraph-compat (toposort + dijkstra on `&Graph`) | 15.29 ms ± 0.77 | 16.75 ms ± 0.95 | **+9.5%** |
| native mirt (`topological_order` + dijkstra) | 11.99 ms ± 0.39 | 12.13 ms ± 0.58 | +1.2% (noise) |

**MR 1 (canonical iterator sorting): +~9-10% on the petgraph-compat path
only** (reproducible: +8.1% then +9.5%) — the accepted price of
determinism. Native path unchanged. MR 2 (CI): no runtime impact.

### Cross-library comparison (15 runs, wall build + 30 reps)

| library | wall | vs petgraph | peak RSS |
|---|---|---|---|
| petgraph 0.8.3 | **3.59 ms** ± 0.20 | 1x | 3.5 MiB |
| daggy 0.9 | 3.51 ms ± 0.07 | 0.98x | 3.6 MiB |
| **mirt native** | **12.59 ms** ± 1.57 | **3.5x** | 3.6 MiB |
| **mirt petgraph-compat** | **16.76 ms** ± 1.20 | **4.7x** | 3.6 MiB |
| rustworkx 0.18.1 | 450.2 ms ± 5.3 | 125x* | 14.6 MiB |
| networkx 3.7 | 699.6 ms ± 14.6 | 195x* | 33.8 MiB |

\* includes Python startup. **Memory nearly identical to petgraph**
(3.6 vs 3.5 MiB); mirt stays ~35x ahead of rustworkx and ~55x ahead of
networkx (their walls close to the v0.15.0 round: 445/750 ms). **No new
regression** beyond the +9% compat above: gaps remain the documented
trade-offs (validated build, HashMap adjacency queries).

### Opt-in costs of MR 3 and MR 4

- Criterion `benches/undirected.rs --quick` (same protocol as the MR 3
  round above): `try_undirected` validation n=100 **93.8 µs** (93.7 µs),
  n=1000 **1.14 ms** (1.24 ms), n=5000 **6.60 ms** (6.91 ms) → **stable**.
- MR 4 helper `try_undirected_compacted` (900-node graph with holes after
  100 `remove_node`): **~2.4 ms/call** (clone + strict `try_compact_ids`
  + double validation) — opt-in only, zero when unused.

**Verdict**: only measurable impact = +~9-10% on petgraph algorithms via
`&Graph` (MR 1, price of determinism; lazy sorting is a possible
follow-up, not urgent). Everything else is opt-in or impact-free.
