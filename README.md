<h1 align="center">mirt-core</h1>

<p align="center"><i>MIRT — <b>M</b>ultitree <b>I</b>s a <b>R</b>ecursive <b>T</b>ree</i></p>

A Rust library for **multitrees with constraints**: a DAG in which the subgraph
reachable from any vertex induces a tree — equivalently, no cycles, no
"diamonds", and a unique directed path between comparable nodes
(Furnas & Zacks, CHI'94; Kirsh, CHI'94).

The crate is extracted from [grit-rs](https://github.com/Ciriol/grit-rs) (a
multitree-based task manager), whose domain model is this library.

## Features

- In-memory [`Graph`] model, generic over its **link constraints**
  (`Graph<C: Constraints = Multitree>`): strict multitree by default (cycles /
  diamonds rejected), or `Graph<Dag>` for a general acyclic graph
- Query algorithms: `is_ancestor`, `paths_between`, `lowest_common_ancestor`
  (unique path, strict only), `lowest_common_ancestors` (any DAG),
  `common_ancestors`, `depth`/`height`/`subtree_size`
- Query algorithms: `is_ancestor`, `paths_between`, `lowest_common_ancestor`,
  `common_ancestors`, `depth`/`height`/`subtree_size`
- Manipulation: `duplicate_subtree`, `induced_subtree`, `filter`, `diff_subtrees`, `meld`
- Validation/ops: `check_invariants`, `topological_order`, `transitive_reduction`,
  `canonical_hash`, `random_multitree`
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

## License

MIT — same as grit-rs.
