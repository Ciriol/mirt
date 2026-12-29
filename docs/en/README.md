# mirt-core documentation 🇬🇧

> 🇬🇧 **English** · 🇫🇷 [Version française](../README.md) · [Bilingual wiki](https://github.com/Ciriol/mirt/wiki)

**mirt-core** (v0.17.0) is a Rust library for **constraint-based
multitrees**: a DAG in which the subgraph reachable from any vertex induces a
tree — no cycles, no "diamonds", a unique directed path between comparable
nodes (Furnas & Zacks, CHI'94; Kirsh, CHI'94).

This index lists the **English** documentation (issue #82, English parity
batch). Most guides are French-first; the French index is
[docs/README.md](../README.md).

## Contents

- [Getting started](quickstart.md) — installation, first multitree, constraint sets
- [Visual identity](branding.md) — logo, palette, Gorgone emblem and usage rules
- [Architecture and constraints](architecture.md) — `Graph<C, N, E>`, `Multitree` vs `Dag` vs `DateRooted`, `UniquePath`
- [petgraph-compat](../petgraph-compat.md) — verified petgraph surface on `&Graph` and fail-closed undirected views (`try_undirected()`)
- [Benchmarks](../benchmarks.md) — performance impact of the security fixes (lots A+B) and optimization follow-up
- [Application domains](../domaines.md) — map of domains where a constrained multitree is the right model
- [Roadmap](../roadmap.md) — delivered versions and ongoing work
- [Scientific references](../references.md) — full, link-checked bibliography (DOI/arXiv)

French-only guides (no English translation in this batch): [algorithm
catalogue](../algorithmes.md), [examples](../exemples.md), [replay the batch
workflow on a new machine](../rejouer-batch.md).

## In two lines

```rust
use mirt_core::model::{Graph, Node};

let mut g: Graph = Graph::new();          // Graph<Multitree, Node, ()> strict
for (id, name) in [(1, "root"), (2, "child")] {
    g.add_node(Node::new(id, name));
}
g.link(1, 2).unwrap();                    // Err on cycle or diamond
assert!(g.is_ancestor(1, 2));
```

- [crates.io](https://crates.io/crates/mirt-core) · [docs.rs](https://docs.rs/mirt-core) · [GitHub repository](https://github.com/Ciriol/mirt) · [runnable example](../../examples/genealogy.rs)
