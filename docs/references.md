# Scientific references / Références scientifiques 🇬🇧🇫🇷

> 🇬🇧 **English** (article titles stay in their original language) · 🇫🇷 **Français** — retour à l'[index de la doc](README.md)

Every algorithm in `mirt-core` cites its source in its doc-comment; this file
is the full, link-checked bibliography. / Chaque algorithme de `mirt-core` cite sa
source dans son doc-comment ; ce fichier est la bibliographie complète et
vérifiée (liens). Current version: **v0.17.0** (2026-12-25) + MR 1–4
(Unreleased, 2026-12-26). Consulted
2026-12-26; additions are marked per version — *(v0.4.0)*: weighted
shortest paths, dominators, petgraph interop; *(v0.5.0)*: `DateRooted<C>` opt-in
constraint combinator (domain rules stay out of the default `Multitree`/`Dag`);
*(v0.6.0–v0.17.0 + MR 1–4)*: see the per-version sections below.

## Foundations of the multitree

- Furnas, G. W. & Zacks, J. (1994). *Multitrees: Enriching and Reusing
  Hierarchical Structure*. CHI'94, pp. 330–336. ACM.
  https://doi.org/10.1145/191666.191778 — definition of multitrees; subtree
  reuse (`duplicate_subtree`, `filter`)
- Kirsh, D. (1994). *Celebrating Interdependence*. CHI'94.
  https://adrenaline.ucsd.edu/kirsh/Articles/In_Process/MultiTrees.pdf —
  duality property (descendants of a node always induce a tree; ancestors
  induce a tree when the component has a single root — with several roots
  they induce a forest, see the LCA note in architecture.md); unique path
  between comparable nodes; no-diamond ⟺ unique path
- Wikipedia. *Multitree*. https://en.wikipedia.org/wiki/Multitree —
  equivalent definitions (reachable subgraph induces a tree; butterfly network)

## Ancestry, paths, LCA

- Aho, A. V., Hopcroft, J. E. & Ullman, J. D. (1974). *The Design and Analysis
  of Computer Algorithms*, ch. 4 (LCA problem); see also the 1973 problem
  formulation. https://en.wikipedia.org/wiki/Lowest_common_ancestor —
  `lowest_common_ancestor`
- Fraigniaud, P. arXiv:0909.2733 — https://arxiv.org/abs/0909.2733 and
  arXiv:1407.5011 — https://arxiv.org/abs/1407.5011 (ancestry labeling schemes,
  O(1) variant) — `is_ancestor`
- Afshar, H. & Goodrich, M. T. arXiv:2208.04216. *Exact Learning of Multitrees
  and Almost-Trees Using Path Queries*. https://arxiv.org/abs/2208.04216 —
  `paths_between`
- McKay, B. D. & Piperno, A. (2014). *Practical Graph Isomorphism, II*.
  Journal of Symbolic Computation 60, 94–112.
  https://doi.org/10.1016/j.jsc.2013.09.003 — individualization-refinement
  and canonical labeling background for `canonical_form` / `CanonicalForm`
- Lindeberg et al. (2025). *Inferring DAGs and Phylogenetic Networks from Least
  Common Ancestors*. arXiv:2511.07965. https://arxiv.org/abs/2511.07965 —
  `lowest_common_ancestors` (plural) in general DAGs; strict/general
  realizability dichotomy behind the `Constraints` design
- Harviainen, H., Sommer, T. & Sorge, S. (2026). *Exact and Approximate
  Algorithms for Polytree Learning*. arXiv:2605.03622.
  https://arxiv.org/abs/2605.03622 — polytree learning bounds; related to
  `paths_between` / structure reconstruction

## Invariants, hashing, generation

- arXiv:1709.05709. *Lexico-minimum Replica Placement in Multitrees*.
  https://arxiv.org/abs/1709.05709 — diamond detection (`check_invariants`)
- Frieze, A. & Pegden, W. arXiv:2110.08876. *Multitrees in random graphs*.
  https://arxiv.org/abs/2110.08876 — `random_multitree` generator

## Merge / persistence

- Demaine, E. D., Langerman, S. & Price, E. (2010). *Confluently Persistent
  Tries for Efficient Version Control*. Algorithmica 58(3), 505–520.
  https://doi.org/10.1007/s00453-008-9274-z — `meld` (union constrained to
  stay a multitree)
- Fiat, A. & Kaplan, H. (2003). *Making Data Structures Confluently
  Persistent*. PODC'03. https://doi.org/10.1145/871966.871981
- Liljenzin, F. arXiv:1301.3388. *Confluently Persistent Sets and Maps*.
  https://arxiv.org/abs/1301.3388

## Visualisation

- Graham, M. H. & Kennedy, K. (2001). *Exploring Multiple Trees through DAG
  Representations*; survey of multiple-tree visualisation — graph/TUI exports
  in grit-rs

## v0.4.0 — weighted shortest paths, dominators, petgraph interop

- Dijkstra, E. W. (1959). *A note on two problems in connexion with graphs*.
  Numerische Mathematik 1, 269–271. https://doi.org/10.1007/BF01386390 —
  free PDF: https://ir.cwi.nl/pub/9256/9256D.pdf — `dijkstra`
- Cormen, T. H., Leiserson, C. E., Rivest, R. L. & Stein, C. (2009).
  *Introduction to Algorithms*, 3rd ed., ch. 24.2. MIT Press.
  https://mitpress.mit.edu/9780262033848/ — `dijkstra`
- Hart, P. E., Nilsson, N. J. & Raphael, B. (1968). *A Formal Basis for the
  Heuristic Determination of Minimum Cost Paths*. IEEE Transactions on Systems
  Science and Cybernetics 4(2), 100–107. https://doi.org/10.1109/TSSC.1968.300136
  — `astar`
- Cooper, K. D., Harvey, T. J. & Kennedy, K. (2001). *A Simple, Fast Dominance
  Algorithm*. Software: Practice and Experience 31(6), 567–573.
  https://doi.org/10.1002/spe.185 — free PDF:
  https://www.cs.tufts.edu/~nr/cs257/archive/keith-cooper/dom14.pdf —
  `immediate_dominators` / `dominator_chain` / `dominates`
- petgraph 0.8 (J. Lishman et al.). https://docs.rs/petgraph/latest/petgraph/ ,
  https://github.com/petgraph/petgraph — `visit` traits behind the
  `petgraph-compat` feature

## v0.5.0 — opt-in domain rules (2026-12-15)

No new algorithm; a design change: the grit-rs "date nodes stay rooted" rule
moved out of the core into the opt-in `DateRooted<C>` constraint combinator,
so the default `Multitree`/`Dag` constraints stay purely structural
(Furnas & Zacks, CHI'94; Kirsh, CHI'94, above). `Constraints::check_link` now
also receives the tentative link endpoints `(origin, dest)`.

## v0.6.0 — generic node-id type (2026-12-16)

No new algorithm; a generics change: `Graph` gains a 4th type parameter
`Ix: IndexType` (default `i64`), implemented for `u16, u32, u64, usize, i16,
i32, i64` (`src/index.rs`). Monomorphization makes the type-level cost zero
at CPU (verified by hyperfine benchmarks, see `docs/benchmarks.md`).

## v0.7.0 — stable ids, DAG longest path, lazy closure (2026-12-20)

- Cormen, T. H., Leiserson, C. E., Rivest, R. L. & Stein, C. (2009).
  *Introduction to Algorithms*, 3rd ed., ch. 24.2 (single-source shortest
  paths in directed acyclic graphs; longest path by topological-order
  relaxation, negative costs allowed). MIT Press.
  https://mitpress.mit.edu/9780262033848/ — `dag_longest_path` /
  `dag_longest_path_length` / `dag_longest_path_weighted`
- networkx. *dag_longest_path* (same algorithm, reference implementation).
  https://networkx.org/documentation/stable/reference/algorithms/generated/networkx.algorithms.dag.dag_longest_path.html
- petgraph `StableGraph` (J. Lishman et al.).
  https://docs.rs/petgraph/latest/petgraph/stable_graph/index.html — design
  inspiration for **stable node ids** under `remove_node` (gaps preserved, no
  re-validation needed) + `compact_ids` renumbering on demand

## v0.8.0 — entropy and date modules (2026-12-20)

- Shannon, C. E. (1948). *A Mathematical Theory of Communication*. Bell
  System Technical Journal 27(3), 379–423 ; 27(4), 623–656.
  https://doi.org/10.1002/j.1538-7305.1948.tb01338.x — Shannon entropy
  H(X) = −Σ p·log2 p behind `out_degree_entropy` / `in_degree_entropy`
  (degree distributions) and `normalized_in_degree_entropy` (H / log2 n) ;
  `random_walk_entropy_rate` estimates the entropy rate of a random walk on
  the graph (bits/step) by simulation
- *date* module: engineering, no scientific reference — GEDCOM/Gramps-style
  fuzzy dates (`DateRange`, `parse_date_flexible`: ABT/BEF/AFT/BET..AND/
  FROM..TO) inherited from the grit-rs project ; strict `YYYY-MM-DD` parsing
  (`parse_date`/`format_date`) and grit day bounds (the day starts at 4 a.m.).
  Since v0.17.0 the whole module lives behind the opt-in `dates` feature
  (the `time` crate is otherwise absent from the dependency tree)

## v0.9.0 — topological generations, DOT export (2026-12-20)

- Kahn, A. B. (1962). *Topological sorting of large networks*. Communications
  of the ACM 5(11), 558–562. https://doi.org/10.1145/368996.369025 —
  `topological_order` / `topological_generations` (Kahn's algorithm, layered:
  generation 0 = roots)
- Graphviz — *Graph Visualization Software*.
  https://graphviz.org/ and Ellson, R., Gansner, E. R., Koutsofios, E.,
  North, S. C. & Woodhull, G. (2001). *Graphviz — Open Source Graph Drawing
  Tools*. https://www.graphviz.org/Documentation/TGS/2001/ — `to_dot`
  (DOT format export)

## v0.10.0 — export formats, lexicographic topological sort (2026-12-20)

- GraphML Working Group. *GraphML — Graph Markup Language* (XML graph
  exchange standard, supported by Gephi, yEd, Cytoscape).
  http://graphml.graphdrawing.org/ — `to_graphml`
- networkx. *JSON graph formats* (`node_link_data`, D3.js-style node-link
  convention). https://networkx.org/documentation/stable/reference/readwrite/json_graph.html
  — `to_node_link_json`
- Kahn (1962), above — `lexicographical_topological_sort(key)`: Kahn's
  algorithm with ties broken by a user key (equivalent to networkx
  `lexicographical_topological_sort`)

## v0.12.0 — phylogenetics example (2026-12-20)

- *Newick format* (parenthesized tree exchange standard, 1986).
  https://en.wikipedia.org/wiki/Newick_format — minimal Newick parser in
  `examples/phylo.rs` ; MRCA/clade queries reuse the LCA references above

## v0.15.0 — whole-graph validation, builder, transactions (2026-12-21)

Engineering features (no new algorithm); the design was inspired by the
analysis of the **Radiate** library's graph API (2026-12-21):

- Radiate (P. Kalivas). https://github.com/pkalivas/radiate — `GraphTransaction`
  / `GraphAggregate` patterns analyzed for the integration plan:
  `GraphBuilder` (declarative batch construction, fail-closed
  `build()`), `Graph::transaction()` (clone-on-write atomic transactions with
  `commit` / `commit_with` / rollback), `validate_global()` +
  `GlobalConstraints` (structured whole-graph validation with witnesses),
  `try_compact_ids()` (strict `compact_ids` variant)

## v0.16.0 — betweenness, modularity, CIDR demo (2026-12-21)

- Brandes, U. (2001). *A Faster Algorithm for Betweenness Centrality*.
  Journal of Mathematical Sociology 25(2) — `betweenness_centrality`
  (unweighted O(V·E): BFS from every source then dependency accumulation
  in reverse BFS order; incoming semantics for directed graphs).
  Ref mirrored from `src/centrality.rs`.
- Newman, M. E. J. & Girvan, M. (2004). *Finding and evaluating community
  structure in networks*. Physical Review E 69 — `modularity` (partition
  score on the undirected projection). Ref mirrored from `src/community.rs`.
- CIDR demo `examples/cidr_lpm.rs`: network engineering (longest-prefix
  match, RFC1918 aggregates) — no scientific reference.

## v0.17.0 — centralities, communities, k-core, readers, Dilworth (2026-12-25)

- Sabidussi, G. (1966). *The centrality index of a graph*. Psychometrika
  31(4) — foundation of degree centrality.
- Freeman, L. C. (1979). *Centrality in social networks: conceptual
  clarification*. Social Networks 1(3) — `degree_centrality`
  (n−1 normalization).
- Wasserman, S. & Faust, K. (1994). *Social Network Analysis: Methods and
  Applications*. Cambridge University Press — improved closeness scaling
  (unreachable nodes) behind `closeness_centrality`.
- Dekker, A. (2005). *Conceptual Distance in Social Networks*. Journal of
  Social Structure — `harmonic_centrality` (sum of reciprocal distances,
  robust to disconnected graphs).
- Raghavan, U. N., Albert, R. & Kumara, S. (2007). *Near linear time
  algorithm to detect community structures in large-scale networks*.
  Physical Review E 76 — `label_propagation_communities`.
- Blondel, V. D., Guillaume, J.-L., Lambiotte, R. & Lefebvre, E. (2008).
  *Fast unfolding of communities in large networks*. Journal of
  Statistical Mechanics — `louvain_communities`.
- Batagelj, V. & Zaveršnik, M. (2003). *An O(m) Algorithm for Cores
  Decomposition of Networks* — k-core decomposition (`src/structure.rs`).
- Watts, D. J. & Strogatz, S. H. (1998). *Collective dynamics of
  'small-world' networks*. Nature 393 — clustering coefficient
  (`clustering`, `transitivity`).
- Dilworth, R. P. (1950). *A Decomposition Theorem for Partially Ordered
  Sets*. Annals of Mathematics 51(1) — Dilworth's theorem behind
  `max_antichain` / `min_chain_cover` / `is_antichain` (poset induced by
  reachability, `src/model.rs`).
- Node-link JSON / GraphML readers: conventions already cited in v0.10.0
  (networkx `node_link_data`, GraphML Working Group) — `src/io.rs`;
  `AutoImport` / `RoutedImport` / `classify_constraints`: engineering.
- Eigenvector centrality **deliberately absent**: nilpotent adjacency
  matrix on a DAG (see `src/centrality.rs`); measure semantics mirrored
  from networkx (`core_number`, `clustering`, `modularity`,
  `louvain_communities`).

All v0.16.0/v0.17.0 citations above mirror the doc-comments of
`src/centrality.rs`, `src/community.rs`, `src/structure.rs` and
`src/model.rs` (real references only).

## Unreleased — MR 1–4, petgraph-compat reliability (2026-12-26)

Engineering, no new algorithm: `petgraph-compat` iterators in canonical
sorted order (MR 1, PR #62), checked-feature CI matrix (MR 2, PR #63),
fail-closed undirected view `try_undirected()` built on petgraph's
`UndirectedAdaptor` (MR 3, PR #64 —
https://docs.rs/petgraph/latest/petgraph/visit/struct.UndirectedAdaptor.html),
`try_undirected_compacted()` helper for holed ids (MR 4, PR #65).
Algorithmic references for the exposed undirected algorithms (bridges,
matching, DSATUR coloring, Kruskal/Prim, articulation points): petgraph
https://docs.rs/petgraph/latest/petgraph/ and Cormen et al. (2009), above.
