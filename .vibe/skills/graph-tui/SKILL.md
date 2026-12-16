---
name: graph-tui
description: Load when building or working on a terminal UI (ratatui TUI) to visualize, explore or navigate mirt multitree/DAG graphs — e.g. adding a TUI example, a graph browser, or interactive graph inspection in this project.
---

# graph-tui — TUI ratatui au-dessus des graphes mirt

Ce skill guide la création d'une interface terminal (TUI) pour visualiser et
naviguer dans des graphes `mirt-core` (multitrees / DAG contraints).

## Principes

- **La bibliothèque reste headless** : aucun code TUI dans `src/`. La TUI vit
  dans `examples/` (ex. `examples/tui.rs`, lancé via `cargo run --example tui`)
  ou dans un crate/binaire séparé si elle grossit. `ratatui` et `crossterm`
  sont des **dev-dependencies** (ou dépendances du crate TUI séparé), jamais
  des dépendances de `mirt-core`.
- Edition 2024, Rust 1.89 — respecter `rust-version` du `Cargo.toml`.
- Ne pas dupliquer la logique métier : la TUI ne fait qu'afficher l'état du
  `Graph` et appeler les algorithmes existants.

## API mirt à brancher dans la TUI

- Modèle : `mirt_core::model::{Graph, Node, NodeData, NodeId, Status}`,
  contraintes `Graph<C: Constraints = Multitree>`, `Dag`, `DateRooted`.
- Construction : `Graph::new()`, `g.add_node(Node::new(id, label))`,
  `g.link(a, b)` (parent -> enfant).
- Requêtes utiles pour un panneau de détails : `g.status(id)`,
  `g.ancestor_ids(id)`, `g.descendant_ids(id)` si dispo, `g.is_ancestor(a, b)`,
  `g.lowest_common_ancestor(a, b)` / `lowest_common_ancestors`,
  `g.paths_between(a, b)`, `g.depth(id)` / `g.height(id)`.
- Poids/chemins : `mirt_core::shortest_path::ShortestPaths` (`dijkstra`, `astar`).
- Export/algorithmes externes : feature `petgraph-compat` (`&Graph` implémente
  les traits `visit` de petgraph — ex. export DOT comme dans
  `examples/genealogy.rs`).

## Boucle TUI type (ratatui + crossterm)

1. Terminal raw mode + alternate screen (`crossterm::terminal`), restauration
   propre dans un guard `Drop` (même en cas de panic).
2. État : `Graph` + nœud sélectionné (`NodeId`) + mode (navigation / détail).
3. Rendu : un panneau graphe (liste hiérarchique indentée, ou layout simple
   par profondeur via `g.depth(id)`) + un panneau détails du nœud
   sélectionné (payload `Display`, `status`, ancêtres, LCA avec un autre
   nœud).
4. Événements : flèches/haut-bas pour déplacer la sélection, `Entrée` pour
   plier/déplier un sous-arbre, `q` pour quitter, `r` pour recharger.
5. Pas de `unwrap` dans le binaire TUI hors `examples` (règle clippy du projet :
  `#![allow(clippy::unwrap_used)]` uniquement dans les examples).

## Commandes

```bash
cargo run --example tui                 # lancer la TUI
cargo check --examples                  # vérifier sans lancer
cargo clippy --examples -- -D warnings  # lint
cargo test                              # la bibliothèque ne doit pas régresser
```

## Pièges

- Un multitree autorise **plusieurs parents** (pas de diamant) : ne pas
  supposer un arbre binaire ni un seul parent.
- `NodeId` est générique (`Ix: IndexType`, i64 par défaut) — ne pas hardcoder
  `i64` dans la TUI si le graphe est instancié avec un autre index.
- Le TUI doit rester utilisable sur un graphe vide et un graphe à un nœud.
- Ne pas éditer `src/` pour les besoins de la TUI ; si une donnée manque,
  exposer proprement via l'API publique d'abord.

## Showcase — de belles images pour illustrer la bibliothèque

### Scénarios de démo prêts à l'emploi
Graphes de démonstration embarqués dans l'exemple TUI (`--demo <nom>`) :
1. **Généalogie** — reprendre le graphe de `examples/genealogy.rs`
   (pierre/marie → jean, claire/paul → luc, jean+luc → anna).
2. **Arbre de tâches façon grit** — `Graph<DateRooted<Multitree>>` avec nœuds
   date `YYYY-MM-DD` : une tâche racine distribuée sur plusieurs jours.
3. **Organigramme / taxonomie** — un même nœud classé sous plusieurs parents
   (plusieurs hiérarchies croisées, cas d'usage Furnas & Zacks CHI'94).
4. **Prérequis de cours / dépendances de build** — `Graph<Dag>` pour montrer la
   variante DAG général (diamants autorisés).
5. **Multitree aléatoire** — `random_multitree(n)` pour un visuel dense.

### Pipeline de rendu d'images
- **Vectoriel (README / docs)** : export DOT via la feature `petgraph-compat`
  (comme `examples/genealogy.rs`) puis `dot -Tsvg` / `dot -Tpng` (graphviz).
- **Capture TUI en PNG (headless, reproductible en CI)** : mode `--shot out.png`
  dans l'exemple — `ratatui::backend::TestBackend` + `terminal.draw(...)`,
  puis conversion du `Buffer` en `image::ImageBuffer` (1 cellule = 1 pixel
  coloré fg/bg, ou bloc 8×16 avec une police bitmap) et sauvegarde PNG.
- **Alternative** : enregistrer une session ANSI (`asciinema` / `script`) et
  convertir en GIF/SVG animé pour le README.

### Mise en scène
- Couleur par `Status` du nœud (pending / in progress / completed).
- Surligner le **chemin unique** entre deux nœuds sélectionnés
  (`g.paths_between(a, b)`) et le `lowest_common_ancestor`.
- Layout par profondeur (`g.depth(id)`) avec connecteurs `│ └ ─` — dans un
  multitree strict aucun croisement d'arêtes n'est nécessaire.

### Stockage
Images générées dans `docs/assets/` (ou `assets/`), référencées depuis
`README.md` / `README.fr.md` et `docs/`.

## Suivi projet

Consigner l'avancement dans le vault clin du projet
(`~/Documents/Vaults-clin/mirt Vault`), note dédiée TUI, frontmatter avec
`title` = nom de fichier et `updated_at` (unix).
