# Exemples 🇫🇷

> 🇫🇷 **Français** · 🇬🇧 [English](../README.md) · retour à l'[index](README.md)

## Arbre généalogique exécutable — `examples/genealogy.rs`

```text
cargo run --example genealogy --features petgraph-compat
```

Construit une petite famille (deux parents par enfant — toujours un multitree
valide, pas de diamant), interroge LCA / ancêtres / statuts, propage une
complétion avec `backprop`, et exporte le graphe en **DOT Graphviz** via
petgraph (`Dot::with_attr_getters`, labels = noms des nœuds) :

```text
cargo run --example genealogy --features petgraph-compat | dot -Tsvg > famille.svg
```

## Contraintes : strict, DAG, nœuds date

```rust
use mirt_core::constraints::{Dag, DateRooted, Multitree};
use mirt_core::model::{Graph, LinkError, Node};

// strict (défaut) : un diamant est rejeté
let mut g: Graph<Multitree> = Graph::new();
// g.link(1,2); g.link(1,3); g.link(2,4);
// assert_eq!(g.link(3, 4), Err(LinkError::Diamond));

// DAG : le diamant passe, le cycle reste interdit
let mut dag: Graph<Dag> = Graph::new();

// règle grit-rs opt-in : un nœud nommé YYYY-MM-DD ne peut pas recevoir de parent
let mut dated: Graph<DateRooted<Multitree>> = Graph::new();
dated.add_node(Node::new(1, "2026-12-15"));
dated.add_node(Node::new(2, "tâche"));
assert_eq!(dated.link(2, 1), Err(LinkError::CannotUnrootDateNode));
```

## Payload personnalisé + poids + plus courts chemins

Voir le test d'intégration complet :
[`tests/generic_payload.rs`](../tests/generic_payload.rs)
(`Graph<Multitree, Task, f64>` avec `link_weighted`, `dijkstra`, LCA).

```rust
// poids d'arêtes + dijkstra sur le payload par défaut
let mut g: Graph<Multitree, Node, f64> = Graph::new();
// g.link_weighted(1, 2, 3.0)?;
// let sp = g.dijkstra(1, Some(2), |a, b| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY));
// sp.path_to(2);
```

## petgraph-compat : algorithmes petgraph sur un multitree

```rust
// cargo build --features petgraph-compat
// use petgraph::algo::toposort;
// let order = toposort(&g, None).unwrap();
```

## Import d'un vault markdown (liens [[wikilinks]])

```text
cargo run --example vault_import -- ~/Documents/Vaults-clin/mirt\ Vault --svg docs/assets/vault-mirt.svg
```

Chaque note `.md` devient un nœud, chaque `[[lien]]` une arête dans un
`Graph<Dag>` (les vaults ont des cycles A↔B). Stats agrégées uniquement :
notes, liens gardés/cycliques ignorés/dangling, diamants, plus longue chaîne
de références (`dag_longest_path`).
