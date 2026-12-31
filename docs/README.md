# Documentation mirt-core 🇫🇷

> 🇫🇷 **Français** · 🇬🇧 [English](en/README.md) · [Wiki bilingue](https://github.com/Ciriol/mirt/wiki)

**mirt-core** (v0.19.0) est une bibliothèque Rust pour **multitrees à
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

Depuis v0.17.0 : **plan d'intégration jgrapht-rs phases 1–5** — module
`centrality` (closeness/harmonique/degrés), module `structure` (k-core,
clustering, transitivity), détection de communautés (label propagation +
Louvain), énumération & transformations (`count_paths`,
`all_topological_sorts`, `is_antichain`, `contract_nodes`, `union`,
`intersection`, `difference`), paire de Dilworth (`max_antichain` /
`min_chain_cover`), **readers** node-link JSON et GraphML (features
opt-in), **classifieur de contraintes** (`classify_constraints`) et
**imports routés** (`auto_from_*` / `routed_from_*`, cycliques vers
petgraph — issue #7 close) ; **`time` passe en opt-in** derrière la
feature `dates` (BREAKING : arbre de dépendances par défaut 21 → 17
crates) ; rendu TUI migré vers **skrifa** (RUSTSEC-2026-0192 résolu).

En cours (**Unreleased**) : **chantier A2 — l'adjacence quitte le payload pour
le graphe** (BREAKING, note vault 126) : les listes `parents`/`children`
vivent dans le champ privé `Graph::adj` (invariant dense, une entrée par
nœud), le trait `NodeData` est réduit à `{ id, set_id, is_date_node,
label_hash }`, et l'adjacence se lit via les accesseurs publics
`Graph::children(id)` / `Graph::parents(id)` ; le format serde passe en v2
(`nodes` + `links` triés, fail-closed dans les deux sens). `classify_raw_structure`
expose le classifieur sur listes brutes nœuds/liens, et le module `conversion` (feature
`petgraph-compat`) ajoute `from_petgraph`, `to_petgraph` et
`project_petgraph` avec `IdMap` bidirectionnel, projections induites et
arêtes frontières. Les conversions sont fail-closed et préservent les poids ;
`petgraph::StableGraph` reste hors scope. `Graph::try_undirected()` ajoute une
vue non orientée fail-closed pour les algorithmes petgraph (ids compacts
`0..n`, adjacences/poids cohérents et graphe simple), avec tests
différentiels contre des références `Undirected` natives ;
`Graph::try_undirected_compacted()` en est le pendant pour ids stables à
trous (copie compactée + maps d'ids bidirectionnelles).

Le chantier **canonisation** (Unreleased, BREAKING) ajoute `CanonicalForm` et
`canonical_form` pour les graphes orientés non pondérés, avec individualisation-
raffinement, budget de travail et plafond de nœuds. Les anciens calculs WL sont renommés
`wl_fingerprint` / `wl_fingerprint_fast` ; `canonical_hash_fast` est supprimé.
`canonical_hash` hashe la forme exacte mais reste un `u64` susceptible de
collisionner : comparer `CanonicalForm` pour l'égalité exacte de la
représentation colorée par `label_hash`.

## Sommaire

- [Guide de démarrage](guide-demarrage.md) — installation, premier multitree, contraintes
- [Identité visuelle](branding.md) — logo, palette, emblème Gorgone et règles d’utilisation
- [Architecture et contraintes](architecture.md) — `Graph<C, N, E>`, `Multitree` vs `Dag` vs `DateRooted`, `UniquePath`
- [Catalogue des algorithmes](algorithmes.md) — requêtes, LCA, dominateurs, plus courts chemins, formes canoniques et empreintes WL
- [petgraph-compat](petgraph-compat.fr.md) — algorithmes orientés vérifiés sur `&Graph` et algorithmes non orientés via la vue fail-closed `try_undirected()` (aussi [EN](petgraph-compat.md))
- Conversions possédées et projections avec `IdMap` — [catalogue des algorithmes](algorithmes.md) et [guide petgraph-compat](petgraph-compat.fr.md)
- [Exemples](exemples.md) — arbre généalogique, payload personnalisé, poids, petgraph-compat, CIDR, OneMax
- [Domaines d'application](domaines.fr.md) — carte des cas d'usage (GA, vaults, CIDR, phylo, curriculæ…) et contrainte mirt adaptée (aussi [EN](domaines.md))
- [Benchmarks](benchmarks.fr.md) — impact perfs des correctifs de sécurité (lots A+B) et follow-up d'optimisation (aussi [EN](benchmarks.md)) ; historique cross-bibliothèques sur le [wiki](https://github.com/Ciriol/mirt/wiki/Benchmarks)
- [Feuille de route](roadmap.md) — versions livrées et chantiers
- [Rejouer le workflow batch sur une nouvelle machine](rejouer-batch.md) — installation, `doctor` sans appel API, tests shim et smoke réel payant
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
