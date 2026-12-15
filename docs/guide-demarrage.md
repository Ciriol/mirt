# Guide de démarrage 🇫🇷

> 🇫🇷 **Français** · 🇬🇧 [English](../README.md) · retour à l'[index](README.md)

## Installation

```toml
[dependencies]
mirt-core = "0.5"
# pour faire tourner les algorithmes de petgraph sur un &Graph :
mirt-core = { version = "0.5", features = ["petgraph-compat"] }
```

## Premier multitree

```rust
use mirt_core::model::{Graph, Node};

let mut g: Graph = Graph::new(); // Graph<Multitree, Node, ()>
g.add_node(Node::new(1, "racine"));
g.add_node(Node::new(2, "enfant"));
g.link(1, 2).unwrap();
assert!(g.is_ancestor(1, 2));
```

`link()` valide à l'insertion et renvoie une erreur (`LinkError`) si le lien
créerait un cycle, un diamant, un self-loop, ou existe déjà.

## Les jeux de contraintes

| Contraintes | Règle | Usage |
|---|---|---|
| `Multitree` (défaut) | pas de cycle, pas de diamant | hiérarchie stricte, chemin unique |
| `Dag` | acyclicité seule | historique de versions, fusions criss-cross |
| `DateRooted<C>` (v0.5.0, opt-in) | + un nœud « date » ne peut pas recevoir de parent | règle de grit-rs : `Graph<DateRooted<Multitree>>` |

```rust
use mirt_core::constraints::{Dag, DateRooted};
use mirt_core::model::Graph;

let mut dag: Graph<Dag> = Graph::new();                 // diamants autorisés
let mut dated: Graph<DateRooted> = Graph::new();        // nœuds date enracinés
```

Sous `Dag`, le LCA singulier n'existe plus : utilisez
`lowest_common_ancestors` (pluriel), défini pour tout DAG.

## Payload personnalisé et poids d'arêtes

```rust
use mirt_core::model::{Graph, NodeData, NodeId};
use mirt_core::Multitree;

#[derive(Clone)]
struct MaTache { id: NodeId, parents: Vec<NodeId>, children: Vec<NodeId> }
// impl NodeData for MaTache { … }  (voir tests/generic_payload.rs)

let mut g: Graph<Multitree, MaTache, f64> = Graph::new();
// g.link_weighted(1, 2, 3.0)?; puis g.dijkstra(1, None, |a, b| …);
```

Voir [Exemples](exemples.md) et le test
[`tests/generic_payload.rs`](../tests/generic_payload.rs).

## Exemple exécutable

```text
cargo run --example genealogy --features petgraph-compat
```
construit un petit arbre généalogique, interroge LCA/statuts, et exporte le
graphe en DOT Graphviz — voir [Exemples](exemples.md).
