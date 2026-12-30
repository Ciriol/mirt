# Getting Started 🇬🇧

> 🇬🇧 **English** · 🇫🇷 [Version française](../guide-demarrage.md) · back to the [index](README.md)

## Installation

```toml
[dependencies]
mirt-core = "0.17"
# to run petgraph algorithms on a &Graph:
mirt-core = { version = "0.17", features = ["petgraph-compat"] }
```

## First multitree

```rust
use mirt_core::model::{Graph, Node};

let mut g: Graph = Graph::new(); // Graph<Multitree, Node, ()>
g.add_node(Node::new(1, "root"));
g.add_node(Node::new(2, "child"));
g.link(1, 2).unwrap();
assert!(g.is_ancestor(1, 2));
```

`link()` validates at insertion and returns an error (`LinkError`) if the link
would create a cycle, a diamond, a self-loop, or already exists.

## Constraint sets

| Constraints | Rule | Usage |
|---|---|---|
| `Multitree` (default) | no cycle, no diamond | strict hierarchy, unique path |
| `Dag` | acyclicity only | version history, criss-cross merges |
| `DateRooted<C>` (v0.5.0, opt-in) | + a "date" node cannot receive a parent | grit-rs rule: `Graph<DateRooted<Multitree>>` |

```rust
use mirt_core::constraints::{Dag, DateRooted, Multitree};
use mirt_core::model::Graph;

let mut dag: Graph<Dag> = Graph::new();                 // diamonds allowed
let mut dated: Graph<DateRooted<Multitree>> = Graph::new();  // rooted date nodes
```

Under `Dag`, the singular LCA no longer exists: use
`lowest_common_ancestors` (plural), defined for any DAG.

## Custom payload and edge weights

```rust
use mirt_core::model::{Graph, NodeData, NodeId};
use mirt_core::Multitree;

// Since chantier A2 the payload carries NO adjacency (it lives in the graph,
// read via g.children(id)/g.parents(id)); NodeData is identity + labelling only.
#[derive(Clone)]
struct MyTask { id: NodeId, label: String }
// impl NodeData for MyTask {
//     fn id(&self) -> NodeId { self.id }
//     fn set_id(&mut self, id: NodeId) { self.id = id; }
//     fn label_hash<H: std::hash::Hasher>(&self, state: &mut H) { … }
// }  (full example: tests/generic_payload.rs; or use PayloadNode<MyTask>)

let mut g: Graph<Multitree, MyTask, f64> = Graph::new();
// g.link_weighted(1, 2, 3.0)?; then g.dijkstra(1, None, |a, b| …);
```

See [Examples](../exemples.md) (French) and the test
[`tests/generic_payload.rs`](../../tests/generic_payload.rs).

## Batch construction and transactions (v0.15.0)

```rust
use mirt_core::builder::GraphBuilder;
use mirt_core::constraints::Dag;
use mirt_core::model::Node;

// Declarative construction: links may reference nodes
// declared later (nodes are applied first, then links).
let mut b: GraphBuilder<Dag> = GraphBuilder::new();
b.link(1, 2);
b.add_node(Node::new(1, "A")).unwrap();
b.add_node(Node::new(2, "B")).unwrap();
let g = b.build().unwrap(); // fail-closed global validation at build time
assert!(g.validate_global().is_ok());

// Atomic transaction: working copy, commit or rollback.
let mut g2 = g.clone();
{
    let mut tx = g2.transaction();
    let _ = tx.link(2, 1); // cycle: rejected on the working copy
} // drop without commit = rollback: g2 is strictly unchanged
{
    let mut tx = g2.transaction();
    tx.add_node(Node::new(3, "C")).unwrap();
    tx.link(2, 3).unwrap();
    tx.commit_with(|graph| graph.validate_global()).unwrap(); // validated commit
}
```

`GraphBuilder::build()` **never** returns an invalid graph
(fail-closed): the `BuildError` carries the index of the offending operation
and the structural witness. The operations of a transaction are validated one
by one on the working copy; `commit_with(v)` only applies it if the validator
`v` accepts it. See [Architecture](architecture.md) and the runnable example
[`examples/builder_demo.rs`](../../examples/builder_demo.rs).

## Runnable example

```text
cargo run --example genealogy --features petgraph-compat
```

builds a small genealogical tree, queries LCA/statuses, and exports the
graph to Graphviz DOT — see [Examples](../exemples.md) (French).
