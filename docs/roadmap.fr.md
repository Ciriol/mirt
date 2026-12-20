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

## En cours 🚧

- [ ] **Module `entropy`** — H(degrés out/in), entropie normalisée, taux d'entropie
  de marche aléatoire. Livré dans le code, à documenter.
- [ ] **Exemple `vault_import`** — import vault markdown → `Graph<Dag>`. Fonctionne,
  à stabiliser et documenter.
- [ ] **Démos métier lisibles** — layout SVG en ordre DFS (liens sans croisement),
  démo plan de tâches (DateRooted), snapshots TUI avec glyphes.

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
