<h1 align="center">mirt-core</h1>

<p align="center"><i>MIRT — <b>M</b>ultitree <b>I</b>s a <b>R</b>ecursive <b>T</b>ree</i></p>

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
- Weighted shortest paths (`dijkstra`, `astar`) and **dominators**
  (`immediate_dominators`, `dominator_chain`, `dominates`) on any constrained DAG
- `petgraph-compat` feature: `&Graph` implements petgraph's `visit` traits, so
  every petgraph algorithm (SCC, toposort, connectivity, max flow, …) runs
  directly on a constrained multitree
- Manipulation: `duplicate_subtree`, `induced_subtree`, `filter`, `diff_subtrees`, `meld`,
  `link_weighted`/`edge_weight`/`unlink`
- Validation/ops: `check_invariants`, `has_back_edge`/`has_diamond`,
  `topological_order`, `transitive_reduction`, `canonical_hash` /
  `canonical_hash_fast` / `dfs_sequence_hash`, `random_multitree`
- Domain helpers on the default `Node`: `status`/`backprop`, `sort_children`,
  date-node validation (`date` module)
- Scientific grounding: every algorithm cites its source in its doc-comment;
  full list in [docs/references.md](docs/references.md)

## Example

```rust
use mirt_core::model::{Graph, Node};

let mut g = Graph::new();
g.add_node(Node::new(1, "root"));
g.add_node(Node::new(2, "child"));
g.link(1, 2).unwrap();
assert!(g.is_ancestor(1, 2));
```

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

With the `petgraph-compat` feature, `&Graph` implements petgraph's `visit`
traits, so petgraph's own algorithms run on the constrained graph:

```rust
// cargo build --features petgraph-compat
// use petgraph::algo::toposort;
// let order = toposort(&g, None).unwrap();
```

## License

MIT — same as grit-rs.
