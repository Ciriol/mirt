# Application Domains Compatible with mirt

Map of domains where a **constrained multitree** (or constrained DAG) is the
right model. Established 2026-12-20 through technology watch.

🇫🇷 [Version française](domaines.fr.md)

Reminder of the two base constraints:
- **`Multitree`** (strict): no cycles, no diamonds — unique path between
  two comparable nodes.
- **`Dag`**: acyclic, diamonds allowed.

## Domain Map

| Domain | Concrete formats / tools | mirt constraint | Useful mirt algorithms | Import ease |
|--------|------------------------|-----------------|----------------------|-------------|
| **Genealogy** | Gramps XML `.gramps` / SQLite `.gpkg`, GEDCOM 7.0 | `Dag` (pedigree collapse = diamonds) | `lowest_common_ancestors` (cousins), `ancestor_ids`, `has_diamond` (inbreeding) | Easy — PoC validated |
| **Phylogenetics** | Newick, Nexus, PhyloXML | `Multitree` (strict tree); `Dag` (network with hybridization) | `lowest_common_ancestor` (MRCA), `has_diamond` (hybridization detection), `subtree_size` (clade size), `depth` (distance from root), `topological_generations` (diversification levels) | Easy — `examples/phylo.rs` |
| **Task management** | Todo.txt, TaskPaper, **Taskwarrior JSON**, grit-rs | `Multitree` + `DateRooted`; `Dag` for Taskwarrior | `backprop` statuses, `dag_longest_path` (critical path), LCA | Easy (JSON/text) |
| **Build systems** | Bazel, Nix (content-addressed store, Merkle DAG/CAS) | `Dag` + canonical hash | `dag_longest_path`, dominators (bottlenecks), `check_invariants` | Medium |
| **Data version control** | Dolt / Prolly Trees (commit Merkle DAG) | `Dag` (diamonds = cross-merges) | `meld` (confluent merge), `diff_subtrees`, plural LCA | Medium |
| **Knowledge management** | Obsidian / Logseq (vault = .md + `[[links]]`), Zettelkasten | `Dag` (free cross-links); `Multitree` if strict hierarchy | `paths_between`, LCA, `diff_subtrees`, `has_diamond` | Very easy (markdown) |
| **Curricula / prerequisites** | schema.org `Course` + `coursePrerequisites` (JSON-LD), OWL 2 / RDF, SKOS, SHACL | Prerequisite `Dag` | `dag_longest_path` = longest prerequisite chain, dominators | Easy (JSON-LD/RDF) |
| **Taxonomies / org charts** | SKOS (W3C), multi-parent classifications | `Multitree` if single-parent; `Dag` otherwise | LCA, `subtree_size`, `duplicate_subtree` | Easy |

## Cross-cutting Insights

1. **Two families of needs**: strict hierarchies with subtree reuse
   (tasks, single-parent taxonomies → `Multitree`, unique LCA, `meld`)
   and dense graphs with crossings (genealogy, KM, build, VC → `Dag`,
   plural LCA, `diff_subtrees`).

2. **mirt's canonical hash joins Merkle DAG** (Nix/Bazel/Dolt): same
   content-addressing idea — mirt can serve as a "constraints + queries" layer
   on top of Merkle storage.

3. **The critical path** (`dag_longest_path`, delivered in 0.7.0) is directly
   useful for tasks (grit) and curricula (longest prerequisite chain).

4. **Easiest exchange formats to import**: JSON-LD / JSON
   (Taskwarrior, schema.org), Markdown+links (vaults), XML `.gramps`, SQLite
   `.gpkg`.

## Suggested Next Import Targets (by ease)

1. ✅ **Markdown vault** (clin/Obsidian/Logseq) → `Dag` of links — *done: `examples/vault_import.rs`*
2. **Taskwarrior JSON** → tasks with dependencies — close to grit-rs use case
3. **Gramps** `.gramps` → genealogical `Dag` — PoC already validated
4. **schema.org JSON-LD** (curriculum) → prerequisite `Dag` + `dag_longest_path`

## References

- Furnas & Zacks, CHI'94 — multitrees and multi-parent classifications
- Kirsh, CHI'94 — unique path property
- Cormen et al., ch. 24.5 — longest path in DAG
