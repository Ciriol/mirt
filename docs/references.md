# Scientific references / Références scientifiques 🇬🇧🇫🇷

> 🇬🇧 **English** (article titles stay in their original language) · 🇫🇷 **Français** — retour à l'[index de la doc](README.md)

Every algorithm in `mirt-core` cites its source in its doc-comment; this file
is the full, link-checked bibliography. / Chaque algorithme de `mirt-core` cite sa
source dans son doc-comment ; ce fichier est la bibliographie complète et
vérifiée (liens). Current version: **v0.5.1** (2026-12-15). Consulted
2026-12-13; additions are marked per version — *(v0.4.0)*: weighted
shortest paths, dominators, petgraph interop; *(v0.5.0)*: `DateRooted<C>` opt-in
constraint combinator (domain rules stay out of the default `Multitree`/`Dag`).

## Foundations of the multitree

- Furnas, G. W. & Zacks, J. (1994). *Multitrees: Enriching and Reusing
  Hierarchical Structure*. CHI'94, pp. 330–336. ACM.
  https://doi.org/10.1145/191666.191778 — definition of multitrees; subtree
  reuse (`duplicate_subtree`, `filter`)
- Kirsh, D. (1994). *Celebrating Interdependence*. CHI'94.
  https://adrenaline.ucsd.edu/kirsh/Articles/In_Process/MultiTrees.pdf —
  duality property (descendants AND ancestors of a node induce a tree);
  unique path between comparable nodes; no-diamond ⟺ unique path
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
  `paths_between`, `canonical_hash`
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
