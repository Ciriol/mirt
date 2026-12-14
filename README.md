<h1 align="center">mirt-core</h1>

<p align="center"><i>MIRT — <b>M</b>ultitree <b>I</b>s a <b>R</b>ecursive <b>T</b>ree</i></p>

A Rust library for **multitrees with constraints**: a DAG in which the subgraph
reachable from any vertex induces a tree — equivalently, no cycles, no
"diamonds", and a unique directed path between comparable nodes
(Furnas & Zacks, CHI'94; Kirsh, CHI'94).

The crate is extracted from [grit-rs](https://github.com/Ciriol/grit-rs) (a
multitree-based task manager), whose domain model is this library.

## Features

- In-memory [`Graph`] model with link validation (cycles / diamonds rejected)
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

## License

MIT — same as grit-rs.
