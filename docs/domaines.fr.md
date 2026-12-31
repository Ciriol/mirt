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
| **Build systems** | Bazel, Nix (store content-addressé, Merkle DAG/CAS) | `Dag` pour contraintes/requêtes ; pas de clé CAS sans sérialisation canonique versionnée | `dag_longest_path`, dominateurs (goulots), `check_invariants` | Moyen |
| **VC de données** | Dolt / Prolly Trees (Merkle DAG de commits) | `Dag` (diamants = fusions croisées) | `meld` (fusion confluente), `diff_subtrees`, LCA pluriel | Moyen |
| **Knowledge management** | Obsidian / Logseq (vault = .md + `[[liens]]`), Zettelkasten | `Dag` (liens croisés libres) ; `Multitree` si arborescence stricte | `paths_between`, LCA, `diff_subtrees`, `has_diamond` | Très facile (markdown) |
| **Curricula / prérequis** | schema.org `Course` + `coursePrerequisites` (JSON-LD), OWL 2 / RDF, SKOS, SHACL | `Dag` de prérequis | `dag_longest_path` = chaîne de prérequis la plus longue, dominateurs | Facile (JSON-LD/RDF) |
| **Taxonomies / organigrammes** | SKOS (W3C), classifications multi-parents | `Multitree` si mono-parent ; `Dag` sinon | LCA, `subtree_size`, `duplicate_subtree` | Facile |
| **Réseaux IP** | Tables de routage CIDR (RIB), relations BGP client→fournisseur, arbres de plus courts chemins OSPF, fabrics leaf-spine, arbres multicast | `Multitree` (arbre d'inclusion de préfixes) ; `Dag` (relations AS valley-free, multipath ECMP = diamants) | `lowest_common_ancestor` (plus longue correspondance de préfixe, préfixe commun couvrant de deux hôtes), LPM par descente d'arbre O(profondeur) vs scan naïf O(n), `validate_new_link` (garde-fou anti-boucle), `immediate_dominators` (goulots) | Facile — `examples/cidr_lpm.rs` |
| **Algorithmes génétiques** | Lignée de population GA (liens parent → enfant, crossover = 2 parents), payloads `PayloadNode<Genome>` | `Dag` (crossover = diamants) | `max_antichain` (pool d'évaluation parallèle), `lowest_common_ancestors` (mixage), `dag_longest_path_weighted` (lignée critique), `immediate_dominators` (goulots), `betweenness_centrality` (hubs) | Moyen — `examples/ga_lineage.rs`, `examples/onemax_lineage.rs` (benchmark OneMax) |
| **Analyse de code / scheduling cluster** | Graphes de flot de contrôle (cycliques), scheduling de boucles sur cluster de calcul | `Dag` de condensation SCC (`PayloadNode<LoopInfo>`, poids FLOPs) ; le CFG cyclique brut reste hors de mirt, condensé à l'import | `max_antichain` (lot parallèle), `min_chain_cover` (vagues = makespan), `dag_longest_path_weighted` (chemin critique), `immediate_dominators` (boucles épinglées) | Moyen — `examples/loop_export.rs` |

## Enseignements transverses

1. **Deux familles de besoins** : hierarchies strictes avec réutilisation de
   sous-arbres (tâches, taxonomies mono-parent → `Multitree`, LCA unique, `meld`)
   et graphes denses avec croisements (généalogie, KM, build, VC → `Dag`,
   LCA pluriel, `diff_subtrees`).

2. **Un Merkle DAG/CAS exige une identité de contenu versionnée**
   (Nix/Bazel/Dolt) : `wl_fingerprint*` ne sont pas des formes canoniques.
   `CanonicalForm` est exacte seulement pour la représentation non pondérée
   colorée par les labels hashés et n'est pas une sérialisation stable ;
   `canonical_hash` peut toujours collisionner en 64 bits. Aucune de ces
   valeurs ne doit servir directement de clé CAS. mirt peut modéliser des
   contraintes et requêtes au-dessus d'un stockage Merkle ; les identités de
   contenu exigent une sérialisation canonique versionnée et un hash
   cryptographique approprié.

3. **Le chemin critique** (`dag_longest_path`, livré en 0.7.0) est directement
   utile pour tâches (grit) et curricula (plus longue chaîne de prérequis).

4. **Formats d'échange les plus simples à importer** : JSON-LD / JSON
   (Taskwarrior, schema.org), Markdown+liens (vaults), XML `.gramps`, SQLite
   `.gpkg`.

5. **Les topologies cycliques restent hors de mirt par design** : une
   topologie IP physique (liens redondants, boucles) est cyclique — la
   router vers petgraph `StableGraph` à l'import ; mirt couvre les
   *projections* acycliques (arbre d'inclusion de préfixes, arbre de plus
   courts chemins, relations AS valley-free).

## Prochaines cibles d'import suggérées (par facilité)

1. ✅ **Vault markdown** (clin/Obsidian/Logseq) → `Dag` de liens — *fait : `examples/vault_import.rs`*
2. ✅ **Tables de routage CIDR** → `Multitree` d'inclusion de préfixes + LPM — *fait : `examples/cidr_lpm.rs`*
3. **Taskwarrior JSON** → tâches avec dépendances — proche du cas grit-rs
4. **Gramps** `.gramps` → `Dag` généalogique — PoC déjà validé
5. **schema.org JSON-LD** (curriculum) → `Dag` de prérequis + `dag_longest_path`
6. **Lignée de population GA** → `Dag` avec diamants de crossover — *démos : `examples/ga_lineage.rs`, `examples/onemax_lineage.rs` (OneMax)*
7. **Scheduling de boucles CFG sur cluster** → `Dag` de condensation SCC — *démo : `examples/loop_export.rs`*

## Références

- Furnas & Zacks, CHI'94 — multitrees et classifications multi-parents
- Kirsh, CHI'94 — unique path property
- Cormen et al., ch. 24.5 — plus long chemin en DAG
