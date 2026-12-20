# Roadmap mirt-core

Feuille de route du projet. Dernière mise à jour : 2026-12-20.

🇬🇧 [English version](roadmap.md)

## Livré ✅

| Version | Date | Contenu |
|---------|------|---------|
| v0.1.0 | 2026-12-18 | Extraction depuis grit-rs, multitree strict, première publication crates.io |
| v0.2.0 | 2026-12-14 | Contraintes généralisées `Graph<C: Constraints>`, `Graph<Dag>`, LCA pluriel |
| v0.3.0 | 2026-12-15 | Correctifs revue experte : `nodes` privé, `#[non_exhaustive]`, `[lints]` |
| v0.4.0 | 2026-12-15 | Payload générique `N: NodeData`, poids d'arêtes `E`, dijkstra/astar, dominateurs, petgraph-compat |
| v0.5.0 | 2026-12-15 | `DateRooted<C>` opt-in, contraintes par défaut purement structurelles |
| v0.5.1 | 2026-12-15 | Docs bilingues à jour sur crates.io |
| v0.5.2 | 2026-12-15 | Documentation utilisateur FR complète dans `docs/` |
| v0.6.0 | 2026-12-15 | Généricité `Ix: IndexType` (u16/u32/u64/…) |
| v0.7.0 | 2026-12-20 | `remove_node` + ids stables, `dag_longest_path` O(V+E), fermeture transitive incrémentale |
| v0.7.1 | 2026-12-20 | Correctif détection diamant, hardening robustesse import |
| v0.8.0 | 2026-12-20 | Module `date` (DateRange, parse_date_flexible), module `entropy`, exemple `vault_import`, docs bilingues, AGENTS.md |
| v0.9.0 | 2026-12-20 | `topological_generations()` (couches), `to_dot()` (export Graphviz), keywords/topics enrichis |
| v0.10.0 | 2026-12-20 | `lexicographical_topological_sort()`, `edge_weight_mut()`, `to_graphml()`, `to_node_link_json()` |
| v0.11.0 | 2026-12-20 | Feature `unchecked` (build rapide sans validation), benchmarks cross-librairies documentés |
| v0.12.0 | 2026-12-20 | Exemple `phylo.rs` (parser Newick, MRCA, détection hybridation), phylogénie dans domaines |
| v0.13.0 | 2026-12-20 | Exemple `vault_health.rs` (diagnostic vault : orphelins, liens cassés, hubs, backlinks, verdict de contrainte) + parser partagé, CI tests exemples + actions node24, supply-chain (image png-only, doc deny.toml) |

## En cours 🚧

- [ ] Compléter la documentation des modules `entropy` et `date` (code livré en v0.8.0)
- [x] Stabiliser l'exemple `vault_import` (refactoré sur le parser partagé en v0.13.0)

## Prochaines étapes prévues 📋

### Court terme (v0.8.x)
- [ ] Stabiliser l'API publique en vue de la v1.0
- [ ] Compléter la documentation des modules `entropy` et `date`
- [ ] Ajouter des exemples d'import pour les domaines cibles (voir ci-dessous)
- [ ] audit de sécurité complet avant v1.0

### Moyen terme (v0.9.x → v1.0)
- [ ] **v1.0.0** quand l'API sera jugée stable — SemVer strict à partir de là
- [ ] Intégration continue avec grit-rs (ré-export rétrocompatible)
- [ ] Benchmark suite complète vs petgraph/daggy/rustworkx

### Domaines cibles d'import (veille 2026-12-20)

Par facilité d'implémentation :

1. **Vault markdown** (clin/Obsidian/Logseq) → `Dag` de liens `[[...]]` — *fait (exemple)*
2. **Taskwarrior JSON** → tâches avec dépendances natives
3. **Gramps** `.gramps` XML / `.gpkg` SQLite → `Dag` généalogique (PoC validé)
4. **schema.org JSON-LD** (curricula) → `Dag` de prérequis + `dag_longest_path`
5. **GEDCOM 7.0** → standard interop généalogique

Voir `docs/domains.md` (à créer) pour la carte complète des domaines compatibles.

## Principes directeurs

- **Bibliothèque généraliste** : mirt-core ne contient pas de logique métier.
  Les règles domaine vont dans des combinateurs opt-in (`DateRooted<C>`).
- **Contraintes structurelles pures** : `Multitree` (strict) et `Dag` sont les
  seules contraintes de base. Tout le reste est composition.
- **Performance** : chaque algorithme doit être comparé à petgraph/daggy/rustworkx.
- **Documentation scientifique** : les algorithmes citent leurs sources (CHI'94,
  Cormen, Cooper-Harvey-Kennedy, etc.).
- **Zéro unsafe** : `unsafe_code = "forbid"` dans les lints.
