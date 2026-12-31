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
| **Build systems** | Bazel, Nix (content-addressed store, Merkle DAG/CAS) | `Dag` for constraints/queries; no CAS key without a versioned canonical serialization | `dag_longest_path`, dominators (bottlenecks), `check_invariants` | Medium |
| **Data version control** | Dolt / Prolly Trees (commit Merkle DAG) | `Dag` (diamonds = cross-merges) | `meld` (confluent merge), `diff_subtrees`, plural LCA | Medium |
| **Knowledge management** | Obsidian / Logseq (vault = .md + `[[links]]`), Zettelkasten | `Dag` (free cross-links); `Multitree` if strict hierarchy | `paths_between`, LCA, `diff_subtrees`, `has_diamond` | Very easy (markdown) |
| **Curricula / prerequisites** | schema.org `Course` + `coursePrerequisites` (JSON-LD), OWL 2 / RDF, SKOS, SHACL | Prerequisite `Dag` | `dag_longest_path` = longest prerequisite chain, dominators | Easy (JSON-LD/RDF) |
| **Taxonomies / org charts** | SKOS (W3C), multi-parent classifications | `Multitree` if single-parent; `Dag` otherwise | LCA, `subtree_size`, `duplicate_subtree` | Easy |
| **IP networks** | CIDR routing tables (RIB), BGP customer→provider relations, OSPF shortest-path trees, leaf-spine fabrics, multicast trees | `Multitree` (prefix containment tree); `Dag` (valley-free AS relations, ECMP multipath = diamonds) | `lowest_common_ancestor` (longest prefix match, deepest common cover of two hosts), tree-descent LPM O(depth) vs naive O(n), `validate_new_link` (anti-loop guard), `immediate_dominators` (bottlenecks) | Easy — `examples/cidr_lpm.rs` |
| **Genetic algorithms** | GA population lineage (parent → child links, crossover = 2 parents), `PayloadNode<Genome>` payloads | `Dag` (crossover = diamonds) | `max_antichain` (parallel evaluation pool), `lowest_common_ancestors` (mixing), `dag_longest_path_weighted` (critical lineage), `immediate_dominators` (bottlenecks), `betweenness_centrality` (hubs) | Medium — `examples/ga_lineage.rs`, `examples/onemax_lineage.rs` (OneMax benchmark) |
| **Code analysis / cluster scheduling** | Control-flow graphs (cyclic), loop scheduling on compute clusters | `Dag` of SCC condensation (`PayloadNode<LoopInfo>`, FLOPs weights); the raw cyclic CFG stays out of mirt, condensed at import | `max_antichain` (parallel batch), `min_chain_cover` (waves = makespan), `dag_longest_path_weighted` (critical path), `immediate_dominators` (pinned loops) | Medium — `examples/loop_export.rs` |

## Cross-cutting Insights

1. **Two families of needs**: strict hierarchies with subtree reuse
   (tasks, single-parent taxonomies → `Multitree`, unique LCA, `meld`)
   and dense graphs with crossings (genealogy, KM, build, VC → `Dag`,
   plural LCA, `diff_subtrees`).

2. **Merkle DAG/CAS needs a versioned content identity** (Nix/Bazel/Dolt):
   `wl_fingerprint*` are not canonical forms. `CanonicalForm` is exact only
   for the unweighted label-hash-colored representation and is not a stable
   serialization; `canonical_hash` can still collide in 64 bits. None of these
   values should be used directly as a CAS key. mirt can model constraints and
   queries over Merkle storage; content identities require a versioned
   canonical serialization and an appropriate cryptographic hash.

3. **The critical path** (`dag_longest_path`, delivered in 0.7.0) is directly
   useful for tasks (grit) and curricula (longest prerequisite chain).

4. **Easiest exchange formats to import**: JSON-LD / JSON
   (Taskwarrior, schema.org), Markdown+links (vaults), XML `.gramps`, SQLite
   `.gpkg`.

5. **Cyclic topologies stay out of mirt by design**: a physical IP topology
   (redundant links, loops) is cyclic — route it to petgraph `StableGraph`
   at import; mirt covers the acyclic *projections* (prefix containment
   tree, shortest-path tree, valley-free AS relations).

## Suggested Next Import Targets (by ease)

1. ✅ **Markdown vault** (clin/Obsidian/Logseq) → `Dag` of links — *done: `examples/vault_import.rs`*
2. ✅ **CIDR routing tables** → `Multitree` prefix containment tree + LPM — *done: `examples/cidr_lpm.rs`*
3. **Taskwarrior JSON** → tasks with dependencies — close to grit-rs use case
4. **Gramps** `.gramps` → genealogical `Dag` — PoC already validated
5. **schema.org JSON-LD** (curriculum) → prerequisite `Dag` + `dag_longest_path`
6. **GA population lineage** → `Dag` with crossover diamonds — *demos: `examples/ga_lineage.rs`, `examples/onemax_lineage.rs` (OneMax)*
7. **CFG loop scheduling on a cluster** → SCC condensation `Dag` — *demo: `examples/loop_export.rs`*

## References

- Furnas & Zacks, CHI'94 — multitrees and multi-parent classifications
- Kirsh, CHI'94 — unique path property
- Cormen et al., ch. 24.5 — longest path in DAG
