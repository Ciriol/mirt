# Scientific references

Sources used for the algorithms implemented in `mirt-core` (`src/`).
Consulted 2026-12-13; rows marked *(added 2026-12-15)* cover the v0.4.0
generalization (weighted shortest paths, dominators, petgraph interop).
Raw notes: vault `src-35`.

| Source | Used for |
|---|---|
| Furnas, G. W. & Zacks, J. (1994). *Multitrees: Enriching and Reusing Hierarchical Structure*. CHI'94, Boston. | Definition of multitrees; subtree reuse (`duplicate_subtree`, `filter`) |
| Kirsh, D. (1994). *Celebrating Interdependence*. CHI'94. https://adrenaline.ucsd.edu/kirsh/Articles/In_Process/MultiTrees.pdf | Duality property (descendants AND ancestors of a node induce a tree); unique path between comparable nodes; no-diamond ⟺ unique path |
| Wikipedia. *Multitree*. https://en.wikipedia.org/wiki/Multitree | Equivalent definitions (reachable subgraph induces an undirected tree; butterfly network) |
| Aho, Hopcroft & Ullman (1973), LCA problem. https://en.wikipedia.org/wiki/Lowest_common_ancestor | `lowest_common_ancestor` |
| Fraigniaud, P. arXiv:0909.2733 / arXiv:1407.5011 — ancestry labeling schemes | `is_ancestor` (interval labeling possible thanks to the multitree duality; O(1) variant) |
| arXiv:2208.04216 — *Exact Learning of Multitrees and Almost-Trees Using Path Queries* | `paths_between`, `canonical_hash` |
| arXiv:1709.05709 — *Lexico-minimum Replica Placement in Multitrees* | Diamond detection (`check_invariants`) |
| arXiv:2110.08876 — Frieze & Pegden, *Multitrees in random graphs* | `random_multitree` generator (neighbouring notion) |
| Demaine et al., *Confluently Persistent Tries for Efficient Version Control* | `meld` (union constrained to stay a multitree) |
| Graham, M. (1997/2001). *Exploring Multiple Trees through DAG Representations* / survey of multiple tree visualisation | graph/gtui visual exports |
| Lindeberg et al. (2025). *Inferring DAGs and Phylogenetic Networks from Least Common Ancestors*. arXiv:2511.07965 | `lowest_common_ancestors` (plural) in general DAGs; strict/general realizability dichotomy behind the `Constraints` design (added 2026-12-18) |
| Harviainen, Sommer & Sorge (2026). *Exact and Approximate Algorithms for Polytree Learning*. arXiv:2605.03622 | polytree learning bounds; related to `paths_between` / structure reconstruction (added 2026-12-18) |
| Dijkstra (1959), *A note on two problems in connexion with graphs*; Cormen, Leiserson, Rivest & Stein, *Introduction to Algorithms*, ch. 24.2 | `dijkstra` in `shortest_path` (added 2026-12-15) |
| Hart, Nilsson & Raphael (1968), *A Formal Basis for the Heuristic Determination of Minimum Cost Paths* | `astar` in `shortest_path` (added 2026-12-15) |
| Cooper, Harvey & Kennedy (2001), *A Simple, Fast Dominance Algorithm* | `immediate_dominators` / `dominator_chain` / `dominates` in `dominators` (added 2026-12-15) |
| petgraph crate (docs.rs/petgraph 0.8), `visit` traits | `petgraph-compat` feature: petgraph algorithms run on `&Graph<C, N, E>` (added 2026-12-15) |
