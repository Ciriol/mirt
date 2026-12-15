# Feuille de route 🇫🇷

> 🇫🇷 **Français** · 🇬🇧 [English](../README.md) · retour à l'[index](README.md)
> Miroir du [wiki — Roadmap](https://github.com/Ciriol/mirt/wiki/Roadmap) (qui fait foi).

## Livré

- **v0.5.1** (2026-12-15) — patch documentaire : README bilingue avec badges
  affiché sur crates.io, `CONTRIBUTING.md`, répertoire `docs/` en français.
- **v0.5.0** (2026-12-15) — règle « nœud de date » **opt-in** via le combinateur
  `DateRooted<C>` (`Graph<DateRooted<Multitree>>` = ancien comportement) ;
  `Constraints::check_link` reçoit `(g, origin, dest)` avec graphe générique
  sur `G`. Publié crates.io + release GitHub + CI verte.
- **v0.4.0** (2026-12-15) — bibliothèque généraliste : payload `N: NodeData`,
  poids d'arêtes, `dijkstra`/`astar`, dominateurs, feature `petgraph-compat`.
- **v0.3.0** — encapsulation (`nodes` privé), `[lints]`, `#[non_exhaustive]`.
- **v0.2.0** — contraintes généralisées (`Graph<C>`, `Dag`, LCA pluriel).
- **v0.1.0** — extraction du multitree strict depuis grit-rs.

## En cours / avant la v1

- [ ] Adapter grit-rs à la 0.5.x (breaking : `g.nodes()` , enums
  `#[non_exhaustive]`, `check_link` générique, règle date opt-in)
- [ ] Variante « meld DAG » pour `Graph<Dag>`
- [ ] **Perf** : `validate_new_link` clone le graphe par lien (O(V+E)) ;
  `transitive_reduction` appelle `paths_between` par arête
- [ ] `expect()` hors tests → `debug_assert!`/`Err`
- [ ] CI : `cargo audit` / `cargo deny`
- [ ] v1.0 quand l'API sera jugée stable

## Idées de veille

LCA dans les DAG (arXiv:2511.07965), polytrees (arXiv:2605.03622), multitrees
par requêtes de chemins (arXiv:2208.04216), Prolly trees / compression succincte
de DAG — voir [references.md](references.md).
