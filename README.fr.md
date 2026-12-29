<h1 align="center">mirt-core</h1>

<p align="center"><i>MIRT — <b>M</b>ultitree <b>I</b>s a <b>R</b>ecursive <b>T</b>ree<br>
« Un multitree est un arbre récursif »</i></p>

<p align="center">🇬🇧 <a href="README.md">English</a> &nbsp;·&nbsp; 🇫🇷 <b>Français</b></p>

<p align="center">
  <a href="https://crates.io/crates/mirt-core"><img src="https://img.shields.io/crates/v/mirt-core.svg" alt="version crates.io"></a>
  <a href="https://docs.rs/mirt-core"><img src="https://docs.rs/mirt-core/badge.svg" alt="docs.rs"></a>
  <a href="https://github.com/Ciriol/mirt/actions/workflows/ci.yml"><img src="https://github.com/Ciriol/mirt/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://mybinder.org/v2/gh/Ciriol/mirt/HEAD?urlpath=lab/tree/binder/demo.ipynb"><img src="https://mybinder.org/badge_logo.svg" alt="Binder"></a>
  <a href="https://codespaces.new/Ciriol/mirt"><img src="https://github.com/codespaces/badge.svg" alt="Ouvrir dans GitHub Codespaces"></a>
</p>

Une bibliothèque Rust pour les **multitrees à contraintes** : un DAG dans
lequel le sous-graphe atteignable depuis chaque sommet induit un arbre —
équivalemment : pas de cycles, pas de « diamants », et un unique chemin
orienté entre deux nœuds comparables (Furnas & Zacks, CHI'94 ; Kirsh, CHI'94).

C'est une bibliothèque **d'usage général** : le graphe est générique sur ses
contraintes de liens, le payload de ses nœuds et le poids de ses arêtes, et la
fonctionnalité optionnelle `petgraph-compat` le branche dans l'écosystème
d'algorithmes de petgraph. Elle a été initialement extraite de
[grit-rs](https://github.com/Ciriol/grit-rs) (un gestionnaire de tâches à
base de multitree), dont le modèle de domaine est le `Node` par défaut.

## Fonctionnalités

- Modèle de graphe en mémoire [`Graph`], générique sur ses **contraintes de
  liens** (`Graph<C: Constraints = Multitree>`), le **payload des nœuds**
  (`N: NodeData = Node`) et le **poids des arêtes** (`E = ()`) : multitree strict
  par défaut (cycles / diamants rejetés), `Graph<Dag>` pour un graphe acyclique
  général, `Graph<Multitree, MonPayload, f64>` pour un usage général pondéré
- Algorithmes de requête : `is_ancestor`, `paths_between`,
  `lowest_common_ancestor` (chemin unique, strict seulement),
  `lowest_common_ancestors` (tout DAG), `common_ancestors`,
  `depth`/`height`/`subtree_size`
- Chemins pondérés : plus courts (`dijkstra`, `astar`) et **plus long en O(V+E)**
  (`dag_longest_path` / `dag_longest_path_length` / `dag_longest_path_weighted`,
  coûts négatifs admis dans un DAG — sémantique networkx/JGraphT), et **dominateurs**
  (`immediate_dominators`, `dominator_chain`, `dominates`) sur tout DAG contraint
- **Centralité de betweenness** (`betweenness_centrality`,
  `betweenness_centrality_normalized`) — Brandes O(V·E), non pondéré orienté :
  révèle goulots et hubs (sémantique networkx/igraph ; petgraph ne l'a pas)
- **Centralités de closeness, harmonique et degré** (`closeness_centrality`,
  `harmonic_centrality`, `degree_centrality` + `in_`/`out_degree_centrality`)
  — sémantique entrante (défaut networkx orienté), scaling Wasserman–Faust
  « improved » pour la closeness, harmonique robuste aux graphes déconnectés
- **Mesures structurelles sur la projection non orientée** (`core_number`,
  `degeneracy`, `clustering_coefficient`, `transitivity`, module `structure`)
  — décomposition en k-cores (Batagelj–Zaversnik) et coefficients de
  clustering (Watts–Strogatz), sémantique networkx
- **Énumération & transformations** (`count_paths`, `all_topological_sorts`
  avec garde `limit` obligatoire, `is_antichain`, **`max_antichain` /
  `min_chain_cover`** (théorème de Dilworth via couplage biparti
  maximum), `contract_nodes` atomique
  + validé par contraintes, **opérations ensemblistes** : `union`
  (disjointe), **`intersection`**, **`difference`**) — comptage de
  chemins par DP, énumération d'ordres topologiques, requêtes de poset et
  chirurgie de graphe
- **Reader node-link JSON** (`from_node_link_json`, module `io`, feature
  `node-link-json`) — import fail-closed (ids dupliqués, cycles, diamants
  et extrémités inconnues rejetés), compatible networkx, construction du
  payload déléguée à une closure
- **Reader GraphML** (`from_graphml`, module `io`, feature `graphml`) —
  import fail-closed symétrique de `to_graphml`, tolérant aux dialectes
  réels (ids string, namespaces, edges avant les nodes) ; graphes dirigés
  uniquement ; le parser `quick-xml` est une dépendance optionnelle,
  activée uniquement par cette feature
- **Classification de contraintes & dispatch auto**
  (`Graph::classify_constraints`, `auto_from_node_link_json` /
  `auto_from_graphml`, issue #7) — détecte si une structure importée est un
  multitree strict, un DAG à diamants, ou cyclique (avec témoins), et
  construit sous les contraintes les plus larges qui l'acceptent
- **Imports pleinement routés** (`routed_from_node_link_json` /
  `routed_from_graphml`, feature `petgraph-compat`, issue #7 complète) —
  identique, mais les données cycliques sont routées vers un
  `petgraph::Graph` au lieu d'un simple témoin
- **Classification de structure brute** (`classify_raw_structure`) —
  classification publique et déterministe de listes brutes nœuds/liens, avec
  témoins ; extrémités non déclarées ajoutées et doublons dédupliqués.
  Utiliser `GraphBuilder` pour une construction fail-closed
- **Conversions et projections petgraph mappées** (`from_petgraph`,
  `to_petgraph`, `project_petgraph`, `IdMap`, feature `petgraph-compat`) —
  conversions fail-closed d'un `petgraph::Graph` possédé dans les deux sens
  et projections induites avec mapping bidirectionnel des IDs et rapport des
  arêtes frontières ; poids préservés, arêtes parallèles internes et poids
  manquants refusés
- **Score de modularité** (`modularity`, module `community`) — Q de
  Newman-Girvan d'une partition sur la projection non orientée (sémantique
  networkx) ; objectif maximisé par les détecteurs ci-dessous
- **Détection de communautés** (`label_propagation_communities`,
  `louvain_communities`, module `community`) — propagation d'étiquettes
  (Raghavan 2007) et Louvain (Blondel 2008, déplacements locaux +
  agrégation) sur la projection non orientée, déterministes pour une graine
  donnée, partitions compatibles avec `modularity`
- Fonctionnalité `petgraph-compat` : `&Graph` implémente les traits `visit` de
  petgraph, donc les algorithmes **orientés** dont les bounds sont satisfaits
  (tri topologique, SCC, accessibilité, dominateurs, export DOT, plus courts
  chemins : dijkstra/astar/bellman-ford/spfa/johnson…) tournent directement
  sur un multitree contraint — [surface vérifiée](docs/petgraph-compat.fr.md)
  (certains algorithmes requièrent des ids compacts 0..n, cf. `compact_ids()` ;
  les ids de nœuds doivent aussi être représentables comme index `usize` — les
  ids négatifs wrappent — vérifié fail-closed par
  `Graph::check_petgraph_node_ids()`, avec fail-fast lisible dans l'impl
  `NodeIndexable`)
- **Algorithmes petgraph non orientés** : `Graph::try_undirected()` retourne un
  `UndirectedAdaptor` fail-closed après contrôle des ids compacts `0..n`, de
  la cohérence adjacences/poids et du graphe simple non orienté. Bridges,
  matchings, coloring, arbres couvrants et points d'articulation sont testés
  différentiellement contre une référence petgraph `Undirected` native ; les
  appels non orientés directs sur `&Graph` ne sont pas une sémantique supportée.
  Les ids stables à trous (par ex. après `remove_node`) sont gérés par
  `Graph::try_undirected_compacted()`, qui compacte une copie et remappe les
  résultats des algorithmes vers les ids d'origine
- Manipulation : `duplicate_subtree`, `induced_subtree`, `filter`,
  `diff_subtrees`, `meld`, `link_weighted`/`edge_weight`/`unlink`,
  `remove_node` (ids stables, trous conservés — comme le `StableGraph` de
  petgraph) / `compact_ids` (renumérotation dense optionnelle)
- Construction par lot : `GraphBuilder` — accumule nœuds/liens dans un
  journal (références avant déclaration autorisées), ne retourne un graphe
  qu'après succès de `validate_global()` (fail-closed, erreurs structurées
  avec index d'opération) ; `build_with_closure()` en opt-in reconstruit la
  fermeture transitive
- Mutations atomiques : `Graph::transaction()` — transactions
  multi-opérations sur un clone privé (MVP clone-on-write) : `commit()` /
  `rollback()` / `commit_with(validateur)` laissent l'original strictement
  inchangé en cas d'erreur, closure incrémentale comprise ;
  `try_compact_ids()` refuse les graphes incohérents au lieu de dropper
  silencieusement liens/poids
- Validation/ops : `check_invariants`, `validate_global` (validation globale
  structurée, avec témoins), `has_back_edge`/`has_diamond`,
  `topological_order`, `transitive_reduction`, `canonical_hash` /
  `canonical_hash_fast` / `dfs_sequence_hash`, `random_multitree` /
  `try_random_multitree` (paramètres de génération fail-closed),
  `try_rebuild_closure` (fermeture transitive incrémentale **fail-closed**
  derrière les checks O(1) — valide le graphe d'abord, P0 MR 2)
- Import robuste : algorithmes durcis sur les chemins audités contre les
  graphes désérialisés incohérents (pas de panic — audit lots A+B + MR P0 ;
  pas une garantie absolue). Sur entrée non fiable : `validate_global`, puis
  `try_rebuild_closure` (fail-closed) — `check_invariants` seul est plus faible
- Helpers de domaine sur le `Node` par défaut : `status`/`backprop`,
  `sort_children`, module `date` (parsing/formatage, derrière la feature
  optionnelle `dates` — sans elle la dépendance `time` disparaît
  totalement). La règle de grit-rs
  « les nœuds de date restent des racines » est **optionnelle** : enveloppez
  vos contraintes dans `DateRooted` (`Graph<DateRooted<Multitree>>`),
  disponible dans toutes les configurations — les
  contraintes par défaut `Multitree`/`Dag` sont purement structurelles
- Fondement scientifique : chaque algorithme cite sa source dans son
  commentaire de doc ; bibliographie complète et vérifiée (liens) dans
  [docs/references.md](docs/references.md)

## Documentation

La documentation utilisateur complète (en français) est dans [`docs/`](docs/) —
[guide de démarrage](docs/guide-demarrage.md), [architecture et
contraintes](docs/architecture.md), [catalogue des algorithmes](docs/algorithmes.md),
[exemples](docs/exemples.md), [feuille de route](docs/roadmap.md).
Bibliographie scientifique : [docs/references.md](docs/references.md).
Workflow batch personnel : [rejouer sur une nouvelle machine](docs/rejouer-batch.md)
— prérequis, `doctor` sans appel API et smoke réel payant.
Wiki bilingue : https://github.com/Ciriol/mirt/wiki

## Références

Sources clés (liste complète avec liens dans [docs/references.md](docs/references.md)) :

- Furnas, G. W. & Zacks, J. (1994). *Multitrees: Enriching and Reusing
  Hierarchical Structure*. CHI'94. [doi:10.1145/191666.191778](https://doi.org/10.1145/191666.191778)
- Kirsh, D. (1994). *Celebrating Interdependence*. CHI'94.
  [PDF](https://adrenaline.ucsd.edu/kirsh/Articles/In_Process/MultiTrees.pdf)
- Dijkstra, E. W. (1959). *A note on two problems in connexion with graphs*.
  Numerische Mathematik 1, 269–271. [doi:10.1007/BF01386390](https://doi.org/10.1007/BF01386390)
- Hart, P. E., Nilsson, N. J. & Raphael, B. (1968). *A Formal Basis for the
  Heuristic Determination of Minimum Cost Paths*. IEEE TSSC 4(2), 100–107.
  [doi:10.1109/TSSC.1968.300136](https://doi.org/10.1109/TSSC.1968.300136)
- Cooper, K. D., Harvey, T. J. & Kennedy, K. (2001). *A Simple, Fast Dominance
  Algorithm*. Software: Practice and Experience 31(6), 567–573.
  [doi:10.1002/spe.185](https://doi.org/10.1002/spe.185)
- Demaine, E. D., Langerman, S. & Price, E. (2010). *Confluently Persistent
  Tries for Efficient Version Control*. Algorithmica 58(3), 505–520.
  [doi:10.1007/s00453-008-9274-z](https://doi.org/10.1007/s00453-008-9274-z)
- Lindeberg et al. (2025). *Inferring DAGs and Phylogenetic Networks from Least
  Common Ancestors*. [arXiv:2511.07965](https://arxiv.org/abs/2511.07965)
- Afshar, H. & Goodrich, M. T. *Exact Learning of Multitrees and Almost-Trees
  Using Path Queries*. [arXiv:2208.04216](https://arxiv.org/abs/2208.04216)

## Exemple

```rust
use mirt_core::model::{Graph, Node};

let mut g: Graph = Graph::new();
g.add_node(Node::new(1, "root"));
g.add_node(Node::new(2, "child"));
g.link(1, 2).unwrap();
assert!(g.is_ancestor(1, 2));
```

Un exemple exécutable d'arbre généalogique (avec export Graphviz DOT) est
dans [`examples/genealogy.rs`](examples/genealogy.rs) :
`cargo run --example genealogy --features petgraph-compat`

Il génère aussi une image SVG stylée (nœuds colorés selon le statut) dans
`docs/assets/genealogy.svg` :

![arbre généalogique multitree](docs/assets/genealogy.svg)

Un exemple **plan de tâches** (le cas d'usage grit-rs : nœud date + tâches
avec statuts, `DateRooted<Multitree>`) se rend pareil :
`cargo run --example tasks` écrit `docs/assets/tasks.svg` :

![plan de tâches](docs/assets/tasks.svg)

Une **TUI interactive ratatui** est aussi disponible (dev-dependencies
uniquement, la bibliothèque reste headless) — `cargo run --example tui`,
ou un snapshot PNG headless avec `--shot` :

```text
cargo run --example tui -- --shot docs/assets/tui-tasks.png
```

![TUI tâches](docs/assets/tui-tasks.png)

(`--demo genealogy` affiche l'arbre généalogique ; le snapshot est rendu avec
de vrais glyphes si une police monospace est disponible, couleurs seules sinon.)

**Vaults markdown** (style Obsidian/Logseq/clin-rs) : import et diagnostic
avec `cargo run --example vault_import -- <vault>` (construit un `Graph<Dag>`
des `[[wikilinks]]`, les liens créateurs de cycles sont ignorés et comptés) et
`cargo run --example vault_health --features petgraph-compat -- <vault>`
(notes orphelines, liens cassés avec suggestions « did you mean », notes
hubs, backlinks, et un **verdict de contrainte** — quelle contrainte mirt le
vault satisfait, ou combien de liens un import `Graph<Dag>` perdrait ; la
couche graphe pleine fidélité est alors un `StableGraph` petgraph, cycles
inclus). Ajouter `--json` pour une sortie exploitable par machine.

**Réseaux IP** : une table de routage CIDR modélisée en **arbre
d'inclusion de préfixes** sur `Graph<Multitree>` (payload personnalisé) —
`cargo run --example cidr_lpm` démontre la plus longue correspondance de
préfixe par descente d'arbre (O(profondeur)) vs scan linéaire naïf (O(n)),
validée identique sur 20 000 requêtes aléatoires seedées, plus le préfixe
commun couvrant le plus profond de deux hôtes via `lowest_common_ancestor`
sur des routes hôtes `/32`. Speedup mesuré (release) : ~2x à 1 000 préfixes,
~10x à 10 000. `--dot arbre.dot` exporte l'arbre. Les préfixes se parsent
depuis des littéraux CIDR (`"10.1.2.0/24".parse::<Prefix>()`), avec des
helpers d'anatomie de subnet (`broadcast`, `hosts()`, `wildcard`…), de
découpage `subnets()` et de summary route `summarize()`.

**Essayez dans votre navigateur, sans rien installer** :
[Binder](https://mybinder.org/v2/gh/Ciriol/mirt/HEAD?urlpath=lab/tree/binder/demo.ipynb)
([miroir de secours](https://gesis.mybinder.org/v2/gh/Ciriol/mirt/HEAD?urlpath=lab/tree/binder/demo.ipynb) sur le BinderHub GESIS si mybinder.org est en panne)
· [GitHub Codespaces](https://codespaces.new/Ciriol/mirt)
· **Notebook d'exemples rejouables** avec graphes SVG inline : [`binder/exemples.ipynb`](binder/exemples.ipynb) — ouvrez-le dans la même session Binder et lancez *Run All* (kernel Rust/evcxr, la 1re cellule compile mirt-core ~1-3 min)

## Contraintes (v0.2.0)

`Graph` vaut `Graph<Multitree>` par défaut : pas de cycles, pas de diamants.
Utilisez `Graph<Dag>` pour un graphe acyclique général où les diamants (fusions
croisées) sont permis — dans ce cas `lowest_common_ancestor` au singulier
n'est pas disponible, utilisez `lowest_common_ancestors` (pluriel), défini
pour tout DAG :

```rust
use mirt_core::constraints::Dag;
use mirt_core::model::{Graph, Node};

let mut g: Graph<Dag> = Graph::new();
// ... ajouter des nœuds, puis un diamant est accepté :
// g.link(1, 2); g.link(1, 3); g.link(2, 4); g.link(3, 4);  // tous Ok
let lcas = g.lowest_common_ancestors(2, 3); // vec![1]
```

Migration depuis 0.1.0 : aucune — `Graph` sans paramètre de type reste le
multitree strict ; seul le code qui nommait explicitement le type dans une
signature doit écrire `Graph<Multitree>`.

Migration depuis 0.2.x (0.3.0, cassant) : `Graph::nodes` est désormais **privé** —
utilisez l'accesseur en lecture seule `nodes()` ; `LinkError`, `Status` et
`SortMode` sont `#[non_exhaustive]` (ajoutez un bras joker lors du filtrage).

Migration depuis 0.3.x (0.4.0, cassant uniquement pour les impls custom de
`Constraints`) : `Graph` devient `Graph<C = Multitree, N = Node, E = ()>` — le
code existant `Graph` / `Graph<Dag>` est inchangé — et
`Constraints::check_link` devient générique :
`fn check_link<N: NodeData, E>(g: &Graph<Self, N, E>) -> Result<(), LinkError>`.

Migration depuis 0.4.x (0.5.0, cassant) : la règle de grit-rs « un nœud de date
ne peut pas être déraciné » n'est plus codée en dur dans `validate_new_link` —
les contraintes par défaut `Multitree` et `Dag` sont désormais purement
structurelles, et un lien dont la destination est nommée `YYYY-MM-DD` est
accepté par défaut. Pour retrouver l'ancien comportement, choisissez
`DateRooted` : `Graph<DateRooted<Multitree>>` (`DateRooted<Dag>` fonctionne aussi). Par ailleurs, `Constraints::check_link` reçoit désormais les
extremités du lien : `fn check_link<N: NodeData, E>(g: &Graph<Self, N, E>,
origin: NodeId, dest: NodeId) -> Result<(), LinkError>`.

Migration depuis 0.5.x (0.6.0, cassant) : `Graph` gagne un 4ᵉ paramètre de type
`Ix: IndexType` — **i64 par défaut**, donc le code `Graph` / `Graph<Dag>`
existant est inchangé et `NodeId` reste exporté (alias de `i64`). `Node`,
`NodeData`, `LinkError`, `SubtreeDiff` et `ShortestPaths` sont désormais génériques
sur `Ix` ; un payload custom écrira `impl NodeData<Ix> for MonPayload`, et
`Constraints::check_link` prend des extrémités `Ix`. Implémenté pour
`u16, u32, u64, usize, i16, i32, i64` — ex. `Graph<Multitree, Node<u32>, (), u32>`
pour des workloads hashés ~12 % plus rapides (mesuré avec hyperfine, n=1000).

Migration depuis 0.6.x (0.7.0, cassant) : `Constraints::check_link` reçoit désormais
le graphe **sans** l'arête tentative `origin -> dest` et doit répondre « l'ajouter
violerait-il la contrainte ? » — les contraintes built-in utilisent des checks de
reachabilité locaux (plus de clone par lien). Les impls custom doivent s'adapter.
Nouvelles API : `remove_node` (ids stables, trous conservés) / `compact_ids`
(renumérotation dense), `dag_longest_path` / `dag_longest_path_length` /
`dag_longest_path_weighted` (O(V+E), coûts négatifs admis), `rebuild_closure`
(fermeture transitive incrémentale — renommée en `try_rebuild_closure`
fail-closed par la MR 2 du P0). Perf : validation de lien ~1 ms -> 164 ns/lien,
build DAG n=1000 : 665 ms -> 39 ms en wall (hyperfine, petgraph 10 ms).

Patch 0.7.1 (2026-12-20) : le chiffre 164 ns/lien ci-dessus était mesuré avec un
check diamant incomplet (bug attrapé par un property test de 2000 ops) ; le check
corrigé coûte **35,8 µs/lien**, toujours ~28× mieux que 0.6.x. Robustesse : plus
de panic sur graphe importé incohérent. 53 tests.

## Performance & CI

- Validation de lien : **~1 ms → 35,8 µs/lien** entre v0.6.0 et v0.7.1 (checks de
  reachabilité locaux, sans clone par lien ; fermeture transitive incrémentale).
  Build+ops DAG n=1000 en wall (hyperfine, même entrée que petgraph/daggy) :
  **665 ms → ~56 ms** (petgraph 10,1 ms, daggy 10,3 ms).
- **Historique des benchmarks version par version** (évolution, pas classement)
  sur le wiki : https://github.com/Ciriol/mirt/wiki/Benchmarks
- **Impact perfs des correctifs de l'audit de sécurité** (lots A+B) et mesures
  du follow-up d'optimisation : [docs/benchmarks.fr.md](docs/benchmarks.fr.md)
  ([EN](docs/benchmarks.md))
- Gates CI : `fmt --check`, `clippy -D warnings`, tests (dont property test),
  MSRV 1.89, **cargo-deny** (licences/bans), **cargo-audit** (RustSec),
  **cargo-semver-checks**, couverture via cargo-llvm-cov.

## mirt-core vs petgraph

mirt-core n'est pas un concurrent de petgraph — c'est une couche **contrainte** au-dessus
des mêmes idées, et la fonctionnalité `petgraph-compat` fait tourner les
algorithmes de petgraph dont les bounds sont satisfaits sur un `&Graph`.
Quand choisir l'un ou l'autre :

| Critère | mirt-core | petgraph |
|---|---|---|
| Invariants structurels | appliqués **à l'insertion** (`link()` renvoie `Err` sur cycle/diamant/…) | aucun — graphe libre, invariants vérifiés à la demande par les algorithmes |
| Jeux de contraintes | modulaires : `Multitree` (strict), `Dag`, combinateurs comme `DateRooted<C>` | — (un seul type de graphe) |
| Payload de nœud | générique `N: NodeData` (adjacence portée par le payload) | `N` générique aussi |
| Algorithmes intégrés | LCA / LCA pluriel, dominateurs, Dijkstra/A*, hashs canoniques, meld, génération aléatoire, diff/duplication de sous-arbres | catalogue d'algorithmes plus vaste (flot max, couplages, SCC, …) |
| Pont écosystème | `petgraph-compat` : traits `visit` supportés + conversions/projections possédées avec `IdMap` | natif, mature |
| Usage typique | structures hiérarchiques à contraintes fortes, arbres temporels (généalogie, phylogénie, chronologies) | graphes d'usage général |

## Payloads génériques, poids, petgraph (v0.4.0)

Branchez votre propre payload de nœud en implémentant `NodeData` ; les poids
vivent sur les liens (`link_weighted`) et alimentent `dijkstra`/`astar` :

```rust
use mirt_core::model::{Graph, NodeData, NodeId};
use mirt_core::Multitree;

#[derive(Clone)]
struct Task { id: NodeId, parents: Vec<NodeId>, children: Vec<NodeId> }
// impl NodeData for Task { … }

let mut g: Graph<Multitree, Task, f64> = Graph::new();
// g.add_node(...); g.link_weighted(1, 2, 3.0)?;
// let sp = g.dijkstra(1, Some(2), |a, b| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY));
// let idom = g.immediate_dominators(1);
```

Cas courant encore plus simple : aucun impl `NodeData` à écrire, `PayloadNode<T>`
(issue #82) stocke en interne l'id, votre payload et les listes d'adjacence, donc
`Graph<Multitree, PayloadNode<MonData>, f64>` fonctionne directement :

```rust
use mirt_core::model::{Graph, PayloadNode};
use mirt_core::Multitree;

let mut g: Graph<Multitree, PayloadNode<String>, f64> = Graph::new();
g.add_node(PayloadNode::new(1, "root".to_string()));
g.add_node(PayloadNode::new(2, "child".to_string()));
g.link_weighted(1, 2, 3.0)?;
// g.get(2)?.payload() == "child" ; adjacence lisible via .parents()/.children()
```

Avec la fonctionnalité `petgraph-compat`, `&Graph` implémente les traits
`visit` de petgraph, donc les algorithmes dont les bounds sont satisfaits
tournent sur le graphe contraint :

```rust
// cargo build --features petgraph-compat
// use petgraph::algo::toposort;
// let order = toposort(&g, None).unwrap();
```

Pour les algorithmes non orientés, ne les appelez pas directement sur
`&Graph` : utilisez `g.try_undirected()` pour obtenir un `UndirectedAdaptor`
validé. La vue refuse les ids non compacts, les adjacences/poids incohérents
et les graphes non simples avant tout algorithme petgraph ; pour les ids
stables à trous (par ex. après `remove_node`), `g.try_undirected_compacted()`
compacte une copie et remappe les résultats vers les ids d'origine. Voir le
[guide de compatibilité](docs/petgraph-compat.fr.md#algorithmes-non-orientés--vérifiés-via-try_undirected).

Pour les `petgraph::Graph` possédés, le module `conversion` ajoute
`from_petgraph`, `to_petgraph` et `project_petgraph`, avec mapping
bidirectionnel `IdMap` et rapport des arêtes frontières. Annoter le type de
contraintes lors des appels à `from_petgraph` ou `project_petgraph`. Les arêtes
parallèles internes et les liens d'adjacence sans poids sont refusés ;
`petgraph::StableGraph` n'est pas couvert par cette première API.

## Licence

MIT — identique à grit-rs.
