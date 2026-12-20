# mirt-core Roadmap

Project roadmap. Last updated: 2026-12-20.

🇫🇷 [Version française](roadmap.fr.md)

## Delivered ✅

| Version | Date | Content |
|---------|------|---------|
| v0.1.0 | 2026-12-18 | Extracted from grit-rs, strict multitree, first crates.io publication |
| v0.2.0 | 2026-12-14 | Generalized constraints `Graph<C: Constraints>`, `Graph<Dag>`, plural LCA |
| v0.3.0 | 2026-12-15 | Expert review fixes: private `nodes`, `#[non_exhaustive]`, `[lints]` |
| v0.4.0 | 2026-12-15 | Generic payload `N: NodeData`, edge weights `E`, dijkstra/astar, dominators, petgraph-compat |
| v0.5.0 | 2026-12-15 | `DateRooted<C>` opt-in, default constraints purely structural |
| v0.5.1 | 2026-12-15 | Bilingual docs updated on crates.io |
| v0.5.2 | 2026-12-15 | Complete French user documentation in `docs/` |
| v0.6.0 | 2026-12-15 | Genericity `Ix: IndexType` (u16/u32/u64/…) |
| v0.7.0 | 2026-12-20 | `remove_node` + stable ids, `dag_longest_path` O(V+E), incremental transitive closure |
| v0.7.1 | 2026-12-20 | Diamond detection fix, import robustness hardening |
| v0.8.0 | 2026-12-20 | `date` module (DateRange, parse_date_flexible), `entropy` module, `vault_import` example, bilingual docs, AGENTS.md |
| v0.9.0 | 2026-12-20 | `topological_generations()` (layers), `to_dot()` (Graphviz export), enriched keywords/topics |
| v0.10.0 | 2026-12-20 | `lexicographical_topological_sort()`, `edge_weight_mut()`, `to_graphml()`, `to_node_link_json()` |
| v0.11.0 | 2026-12-20 | Feature `unchecked` (build rapide sans validation), benchmarks cross-librairies documentés |
| v0.12.0 | 2026-12-20 | `phylo.rs` example (Newick parser, MRCA, hybridization detection), phylogenetics in domains |
| v0.13.0 | 2026-12-20 | `vault_health.rs` example (vault diagnostic: orphans, broken links, hubs, backlinks, constraint verdict) + shared vault parser, CI example tests + node24 actions, supply-chain (image png-only, deny.toml docs) |

## In Progress 🚧

- [ ] Complete documentation for `entropy` and `date` modules (code delivered in v0.8.0)
- [x] Stabilize `vault_import` example (refactored on the shared parser in v0.13.0)

## Planned Next Steps 📋

### Short term (v0.8.x)
- [ ] Stabilize public API in preparation for v1.0
- [ ] Complete documentation for `entropy` and `date` modules
- [ ] Add import examples for target domains (see below)
- [ ] Full security audit before v1.0

### Medium term (v0.9.x → v1.0)
- [ ] **v1.0.0** when the API is deemed stable — strict SemVer from there
- [ ] Continuous integration with grit-rs (backward-compatible re-export)
- [ ] Complete benchmark suite vs petgraph/daggy/rustworkx

### Target import domains (research 2026-12-20)

By implementation ease:

1. **Markdown vault** (clin/Obsidian/Logseq) → `Dag` of `[[...]]` links — *done (example)*
2. **Taskwarrior JSON** → tasks with native dependencies
3. **Gramps** `.gramps` XML / `.gpkg` SQLite → genealogical `Dag` (PoC validated)
4. **schema.org JSON-LD** (curricula) → prerequisite `Dag` + `dag_longest_path`
5. **GEDCOM 7.0** → genealogical interop standard

See `docs/domaines.md` for the complete domain map.

## Guiding Principles

- **General-purpose library**: mirt-core contains no business logic.
  Domain rules go in opt-in combinators (`DateRooted<C>`).
- **Purely structural constraints**: `Multitree` (strict) and `Dag` are the
  only base constraints. Everything else is composition.
- **Performance**: every algorithm must be benchmarked against petgraph/daggy/rustworkx.
- **Scientific documentation**: algorithms cite their sources (CHI'94,
  Cormen, Cooper-Harvey-Kennedy, etc.).
- **Zero unsafe**: `unsafe_code = "forbid"` in lints.
