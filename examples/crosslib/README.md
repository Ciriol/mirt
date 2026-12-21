# Cross-library benchmark harness

> 🇬🇧 **English** · 🇫🇷 [Version française](README.fr.md)

Hyperfine wall-clock comparisons of **mirt-core** against other graph
libraries on **identical graphs and identical workloads**, so that anyone can
inspect the method and re-run the measurements. Published results live on the
wiki ([Benchmarks](https://github.com/Ciriol/mirt/wiki/Benchmarks),
"Cross-library comparison" sections); this directory is the reproducible
harness behind them.

## Files

| File | Role |
|---|---|
| `main.rs` | Rust binary: mirt (validated link-by-link), mirt-builder (`GraphBuilder` fail-closed), petgraph `StableGraph`, petgraph vec `Graph` |
| `rx_nx.py` | Python mirror: rustworkx, networkx — same graph, same workloads, same checksums |
| `README.md` / `README.fr.md` | this method description |

## Method

1. **One shared graph for every library.** A deterministic generator
   (xorshift64, seed=42, n=1000 nodes, forward edges `i<j`, integer weights
   in [1,100]; density `p` via `$DAGBENCH_P`, default 0.003 → 1483 edges)
   is implemented **twice** — in `main.rs` and in `rx_nx.py` — and both
   `emit-edges` outputs must be byte-identical (cross-check with `diff`).
   The edge list is written once to a file and **loaded once per process**,
   so generation cost never sits inside the timed loops.
2. **Identical workloads per library** (30 reps per process): `build30`
   (30 from-scratch builds), `build30_rev` (same edges in reverse order),
   `fair30` (build + toposort + export ×30), `lp30` (build once + 30× global
   longest path, unit costs), `dij30` (build once + 30× dijkstra from node 0,
   stored weights), `rm30` (build once + 30× clone + remove 100 nodes),
   `vg30` (mirt-only `validate_global` ×30).
3. **Functional checksums before timings.** Every mode prints a checksum
   (node counts, longest-path length/cost, dijkstra reachable-count and
   distance sum, remaining nodes after removal). **Checksums must match
   across libraries for a given graph** — only then are the wall times
   comparable. Known normalization: rustworkx excludes the source node from
   its dijkstra mapping (the script adds +1); export formats differ per
   library, so `fair30` checksums are not cross-comparable (timings only).
4. **Measurement.** hyperfine `-N -w 2 -r 10` (whole-process wall time +
   peak RSS, measured natively by hyperfine v2). Python numbers include
   ~30–40 ms of interpreter startup per process — their real per-op costs
   are closer to mirt than the wall suggests.

## Run it

```bash
# 1. build (petgraph is behind the petgraph-compat feature)
cargo build --release --features petgraph-compat --example crosslib

# 2. generate the shared edge list (Rust and Python must agree)
./target/release/examples/crosslib emit-edges > edges.txt
python3 examples/crosslib/rx_nx.py emit-edges > edges_py.txt
diff edges.txt edges_py.txt   # must be identical
# dense variant (builder order-independence demo):
DAGBENCH_P=0.03 ./target/release/examples/crosslib emit-edges > edges_dense.txt

# 3. run workloads — wrap with hyperfine to compare libraries
BIN=./target/release/examples/crosslib
hyperfine -N -w 2 -r 10 \
  "$BIN petgraph-vec build30 edges.txt" \
  "$BIN petgraph build30 edges.txt" \
  "$BIN mirt build30 edges.txt" \
  "$BIN mirt-builder build30 edges.txt"

# python libraries (venv with rustworkx + networkx)
python3 -m venv /tmp/venv-rx && /tmp/venv-rx/bin/pip install rustworkx networkx
hyperfine -N -w 2 -r 10 \
  "/tmp/venv-rx/bin/python examples/crosslib/rx_nx.py rustworkx build30 edges.txt" \
  "/tmp/venv-rx/bin/python examples/crosslib/rx_nx.py networkx build30 edges.txt"

# 4. unchecked variant (mirt without constraint validation): separate target dir
CARGO_TARGET_DIR=target/unchecked cargo build --release \
  --features "petgraph-compat unchecked" --example crosslib
./target/unchecked/release/examples/crosslib mirt build30 edges.txt
```

Libraries: `mirt`, `mirt-builder`, `petgraph` (StableGraph), `petgraph-vec`.
Modes: `emit-edges`, `build30`, `build30_rev`, `fair30`, `lp30`, `dij30`,
`rm30` (mirt + petgraph-stable only — vec `Graph` removal shifts indices),
`vg30` (mirt only). Edges file: 3rd arg, `$DAGBENCH_EDGES`, or `./edges.txt`.

## Caveats (read before quoting numbers)

- **Noisy machine**: the reference machine (i7-4510U) drifts ±15 % between
  identical runs; deltas < ~10 % are not reliable. Ratios matter more than
  absolute times.
- **Python startup** (~30–40 ms/process) is included in rustworkx/networkx
  walls.
- **petgraph validates nothing**: its build is a raw insertion baseline,
  not a like-for-like guarantee comparison. mirt's validated build cost
  (~0.7 µs/link) is the price of constraint checking; the `GraphBuilder`
  trades per-link validation for a fail-closed whole-graph check and is
  order-independent (see the dense-graph results on the wiki).
- Cross-round comparisons: compare **absolute mirt costs**, not ratios —
  petgraph baselines depend on the harness (vec vs StableGraph, node
  insertion loop).

## License

MIT (same as the crate).
