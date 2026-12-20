# Domaines d'application compatibles avec mirt

Carte des domaines où un **multitree contraint** (ou DAG contraint) est le bon
modèle. Établie le 2026-12-20 par veille technologique.

🇬🇧 [English version](domaines.md)

Rappel des deux contraintes de base :
- **`Multitree`** (strict) : pas de cycles, pas de diamants — chemin unique entre
  deux nœuds comparables.
- **`Dag`** : acyclique, diamants admis.

## Carte des domaines

| Domaine | Formats / outils concrets | Contrainte mirt | Algorithmes mirt utiles | Facilité d'import |
|---------|---------------------------|-----------------|-------------------------|-------------------|
| **Généalogie** | Gramps XML `.gramps` / SQLite `.gpkg`, GEDCOM 7.0 | `Dag` (pedigree collapse = diamants) | `lowest_common_ancestors` (cousins), `ancestor_ids`, `has_diamond` (consanguinité) | Facile — PoC validé |
| **Phylogénie** | Newick, Nexus, PhyloXML | `Multitree` (arbre strict) ; `Dag` (réseau avec hybridation) | `lowest_common_ancestor` (MRCA), `has_diamond` (détection hybridation), `subtree_size` (taille clade), `depth` (distance racine), `topological_generations` (niveaux diversification) | Facile — `examples/phylo.rs` |
| **Gestion de tâches** | Todo.txt, TaskPaper, **Taskwarrior JSON**, grit-rs | `Multitree` + `DateRooted` ; `Dag` pour Taskwarrior | `backprop` statuts, `dag_longest_path` (chemin critique), LCA | Facile (JSON/texte) |
| **Build systems** | Bazel, Nix (store content-addressé, Merkle DAG/CAS) | `Dag` + hash canonique | `dag_longest_path`, dominateurs (goulots), `check_invariants` | Moyen |
| **VC de données** | Dolt / Prolly Trees (Merkle DAG de commits) | `Dag` (diamants = fusions croisées) | `meld` (fusion confluente), `diff_subtrees`, LCA pluriel | Moyen |
| **Knowledge management** | Obsidian / Logseq (vault = .md + `[[liens]]`), Zettelkasten | `Dag` (liens croisés libres) ; `Multitree` si arborescence stricte | `paths_between`, LCA, `diff_subtrees`, `has_diamond` | Très facile (markdown) |
| **Curricula / prérequis** | schema.org `Course` + `coursePrerequisites` (JSON-LD), OWL 2 / RDF, SKOS, SHACL | `Dag` de prérequis | `dag_longest_path` = chaîne de prérequis la plus longue, dominateurs | Facile (JSON-LD/RDF) |
| **Taxonomies / organigrammes** | SKOS (W3C), classifications multi-parents | `Multitree` si mono-parent ; `Dag` sinon | LCA, `subtree_size`, `duplicate_subtree` | Facile |

## Enseignements transverses

1. **Deux familles de besoins** : hierarchies strictes avec réutilisation de
   sous-arbres (tâches, taxonomies mono-parent → `Multitree`, LCA unique, `meld`)
   et graphes denses avec croisements (généalogie, KM, build, VC → `Dag`,
   LCA pluriel, `diff_subtrees`).

2. **Le hash canonique mirt rejoint le Merkle DAG** (Nix/Bazel/Dolt) : même idée
   d'adressage par contenu — mirt peut servir de couche « contraintes + requêtes »
   au-dessus d'un stockage Merkle.

3. **Le chemin critique** (`dag_longest_path`, livré en 0.7.0) est directement
   utile pour tâches (grit) et curricula (plus longue chaîne de prérequis).

4. **Formats d'échange les plus simples à importer** : JSON-LD / JSON
   (Taskwarrior, schema.org), Markdown+liens (vaults), XML `.gramps`, SQLite
   `.gpkg`.

## Prochaines cibles d'import suggérées (par facilité)

1. ✅ **Vault markdown** (clin/Obsidian/Logseq) → `Dag` de liens — *fait : `examples/vault_import.rs`*
2. **Taskwarrior JSON** → tâches avec dépendances — proche du cas grit-rs
3. **Gramps** `.gramps` → `Dag` généalogique — PoC déjà validé
4. **schema.org JSON-LD** (curriculum) → `Dag` de prérequis + `dag_longest_path`

## Références

- Furnas & Zacks, CHI'94 — multitrees et classifications multi-parents
- Kirsh, CHI'94 — unique path property
- Cormen et al., ch. 24.5 — plus long chemin en DAG
