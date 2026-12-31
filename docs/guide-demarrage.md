# Guide de démarrage 🇫🇷

> 🇫🇷 **Français** · 🇬🇧 [English](en/quickstart.md) · retour à l'[index](README.md)

## Installation

```toml
[dependencies]
mirt-core = "0.17"
# pour faire tourner les algorithmes de petgraph sur un &Graph :
mirt-core = { version = "0.17", features = ["petgraph-compat"] }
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
use mirt_core::constraints::{Dag, DateRooted, Multitree};
use mirt_core::model::Graph;

let mut dag: Graph<Dag> = Graph::new();                 // diamants autorisés
let mut dated: Graph<DateRooted<Multitree>> = Graph::new();  // nœuds date enracinés
```

Sous `Dag`, le LCA singulier n'existe plus : utilisez
`lowest_common_ancestors` (pluriel), défini pour tout DAG.

## Payload personnalisé et poids d'arêtes

```rust
use mirt_core::model::{Graph, NodeData, NodeId};
use mirt_core::Multitree;

// Depuis le chantier A2 le payload ne porte PLUS d'adjacence (elle vit dans le
// graphe, lue via g.children(id)/g.parents(id)) ; NodeData = identité + labelling.
#[derive(Clone)]
struct MaTache { id: NodeId, label: String }
// impl NodeData for MaTache {
//     fn id(&self) -> NodeId { self.id }
//     fn set_id(&mut self, id: NodeId) { self.id = id; }
//     fn label_hash<H: std::hash::Hasher>(&self, state: &mut H) { … }
// }  (exemple complet : tests/generic_payload.rs ; ou PayloadNode<MaTache>)

let mut g: Graph<Multitree, MaTache, f64> = Graph::new();
// g.link_weighted(1, 2, 3.0)?; puis g.dijkstra(1, None, |a, b| …);
```

Voir [Exemples](exemples.md) et le test
[`tests/generic_payload.rs`](../tests/generic_payload.rs).

## Construction par lot et transactions (v0.15.0)

```rust
use mirt_core::builder::GraphBuilder;
use mirt_core::constraints::Dag;
use mirt_core::model::Node;

// Construction déclarative : les liens peuvent référencer des nœuds
// déclarés plus tard (les nœuds sont appliqués d'abord, puis les liens).
let mut b: GraphBuilder<Dag> = GraphBuilder::new();
b.link(1, 2);
b.add_node(Node::new(1, "A")).unwrap();
b.add_node(Node::new(2, "B")).unwrap();
let g = b.build().unwrap(); // validation globale fail-closed à la construction
assert!(g.validate_global().is_ok());

// Transaction atomique : copie de travail, commit ou rollback.
let mut g2 = g.clone();
{
    let mut tx = g2.transaction();
    let _ = tx.link(2, 1); // cycle : rejeté sur la copie de travail
} // drop sans commit = rollback : g2 est strictement inchangé
{
    let mut tx = g2.transaction();
    tx.add_node(Node::new(3, "C")).unwrap();
    tx.link(2, 3).unwrap();
    tx.commit_with(|graph| graph.validate_global()).unwrap(); // commit validé
}
```

`GraphBuilder::build()` ne renvoie **jamais** un graphe invalide
(fail-closed) : l'erreur `BuildError` porte l'index de l'opération fautive et
le témoin structurel. Les opérations d'une transaction sont validées une par
une sur la copie de travail ; `commit_with(v)` ne l'applique que si le
validateur `v` l'accepte. Voir [Architecture](architecture.md) et l'exemple
exécutable [`examples/builder_demo.rs`](../examples/builder_demo.rs).

## Exemple exécutable

```text
cargo run --example genealogy --features petgraph-compat
```
construit un petit arbre généalogique, interroge LCA/statuts, et exporte le
graphe en DOT Graphviz — voir [Exemples](exemples.md).
