# Documentation mirt-core 🇫🇷

> 🇫🇷 **Français** · 🇬🇧 [English README](../README.md) · [Wiki bilingue](https://github.com/Ciriol/mirt/wiki)

**mirt-core** (v0.16.0) est une bibliothèque Rust pour **multitrees à
contraintes** : un DAG dont le sous-graphe atteignable depuis chaque sommet
induit un arbre — pas de cycles, pas de « diamants », un unique chemin dirigé
entre deux nœuds comparables (Furnas & Zacks, CHI'94 ; Kirsh, CHI'94).

Le graphe est générique sur trois axes : les **contraintes de liens** `C`
(`Multitree` strict par défaut, `Dag`, ou combinateurs comme `DateRooted<C>`),
le **payload des nœuds** `N: NodeData`, et le **poids des arêtes** `E`.

Depuis v0.15.0 : **validation globale structurée** (`validate_global()` +
trait `GlobalConstraints`, erreurs avec témoins), **construction par lot
fail-closed** (`GraphBuilder`, références avant déclaration, erreurs indexées
par opération) et **transactions atomiques** (`Graph::transaction()`, MVP
clone-on-write, atomicité closure comprise) — plan d'intégration issu de
l'analyse Radiate, détails dans les [benchmarks](benchmarks.fr.md) et le
[CHANGELOG](../CHANGELOG.fr.md).

Depuis v0.16.0 : **démo réseaux IP** (`examples/cidr_lpm.rs` — table de
routage CIDR en arbre d'inclusion de préfixes sur `Graph<Multitree>`, plus
longue correspondance de préfixe par descente d'arbre, helpers de données :
`FromStr`, anatomie de subnet, `subnets()`, `summarize()`), **centralité de
betweenness** (`betweenness_centrality`, Brandes O(V·E)) et **score de
modularité** (`modularity`, module `community`, projection non orientée) —
lacunes comblées du comparatif bibliothèques du 2026-12-21 (roadmaps).

## Sommaire

- [Guide de démarrage](guide-demarrage.md) — installation, premier multitree, contraintes
- [Architecture et contraintes](architecture.md) — `Graph<C, N, E>`, `Multitree` vs `Dag` vs `DateRooted`, `UniquePath`
- [Catalogue des algorithmes](algorithmes.md) — requêtes, LCA, dominateurs, plus courts chemins, hashs canoniques
- [petgraph-compat](petgraph-compat.fr.md) — surface **vérifiée** des algorithmes petgraph exécutables sur `&Graph` (aussi [EN](petgraph-compat.md))
- [Exemples](exemples.md) — arbre généalogique, payload personnalisé, poids, petgraph-compat
- [Benchmarks](benchmarks.fr.md) — impact perfs des correctifs de sécurité (lots A+B) et follow-up d'optimisation (aussi [EN](benchmarks.md)) ; historique cross-bibliothèques sur le [wiki](https://github.com/Ciriol/mirt/wiki/Benchmarks)
- [Feuille de route](roadmap.md) — versions livrées et chantiers
- [Références scientifiques](references.md) — bibliographie complète vérifiée (liens DOI/arXiv)

## En deux lignes

```rust
use mirt_core::model::{Graph, Node};

let mut g: Graph = Graph::new();          // Graph<Multitree, Node, ()> strict
for (id, name) in [(1, "racine"), (2, "enfant")] {
    g.add_node(Node::new(id, name));
}
g.link(1, 2).unwrap();                    // Err si cycle ou diamant
assert!(g.is_ancestor(1, 2));
```

- [crates.io](https://crates.io/crates/mirt-core) · [docs.rs](https://docs.rs/mirt-core) · [dépôt GitHub](https://github.com/Ciriol/mirt) · [exemple exécutable](../examples/genealogy.rs)
