<h1 align="center"><img src="docs/assets/branding/mirt-logo.svg" alt="mirt-core" width="360"></h1>

<p align="center"><i>MIRT — <b>M</b>ultitree <b>I</b>s a <b>R</b>ecursive <b>T</b>ree<br>
« Un multitree est un arbre récursif »</i></p>

<p align="center">🇬🇧 <a href="README.md">English</a> &nbsp;·&nbsp; 🇫🇷 <b>Français</b></p>

<p align="center">
  <a href="https://codespaces.new/Ciriol/mirt"><img src="https://github.com/codespaces/badge.svg" alt="Ouvrir dans GitHub Codespaces"></a>
</p>

<p align="center">
  <a href="https://crates.io/crates/mirt-core"><img src="https://img.shields.io/crates/v/mirt-core.svg" alt="version crates.io"></a>
  <a href="https://docs.rs/mirt-core"><img src="https://docs.rs/mirt-core/badge.svg" alt="docs.rs"></a>
  <a href="https://github.com/Ciriol/mirt/actions/workflows/ci.yml"><img src="https://github.com/Ciriol/mirt/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://mybinder.org/v2/gh/Ciriol/mirt/HEAD?urlpath=lab/tree/binder/demo.ipynb"><img src="https://mybinder.org/badge_logo.svg" alt="Lancer Binder"></a>
  <a href="https://codecov.io/gh/Ciriol/mirt"><img src="https://codecov.io/gh/Ciriol/mirt/branch/master/graph/badge.svg" alt="codecov"></a>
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

> En Rust, on adore que le compilateur nous empêche d'écrire des états
> invalides. Pourtant, dès qu'on manipule des graphes — arbres généalogiques,
> dépendances de tâches, routage réseau ou bases de connaissances — on retombe
> sur des structures permissives où un simple lien peut créer un cycle
> silencieux ou corrompre la topologie.
>
> mirt-core résout ce problème : c'est une bibliothèque de multitrees et de DAG
> sous contraintes, fail-closed par défaut, qui garantit vos invariants
> structurels à chaque mutation tout en restant branchée sur l'écosystème
> petgraph.

## Fonctionnalités

- **Modèle de graphe à contraintes** : `Graph` en mémoire, générique sur ses
  **contraintes de liens** (`Graph<C: Constraints = Multitree>` — multitree
  strict par défaut, cycles/diamants rejetés à l'insertion), son **payload de
  nœuds** (`N: NodeData = Node`) et le **poids de ses arêtes** (`E = ()`) ;
  `Graph<Dag>` pour un graphe acyclique général, `Graph<Multitree, MonPayload,
  f64>` pour un usage pondéré
- **Algorithmes de requête & chemins** : ancêtre (`is_ancestor`,
  `paths_between`, `common_ancestors`), plus petit ancêtre commun (singulier
  sur multitrees stricts — id le plus petit, unique à racine unique —, pluriel
  sur tout DAG), plus courts (`dijkstra`,
  `astar`) et **plus longs en O(V+E)** dans un DAG (coûts négatifs admis),
  **dominateurs**
- **Centralités & communautés** : betweenness, closeness, harmonique et degré ;
  score de modularité, propagation d'étiquettes et Louvain
- **Mesures structurelles & énumération** : k-core / clustering / transitivity
  sur la projection non orientée, comptage de chemins, tris topologiques,
  antichaînes et couvertures de chaînes (Dilworth), opérations ensemblistes
  (`union`, `intersection`, `difference`), `contract_nodes` atomique
- **Manipulation & mutations atomiques** : `duplicate_subtree`,
  `induced_subtree`, `filter`, `meld`, `remove_node` (ids stables) /
  `compact_ids`, et `Graph::transaction()` (clone-on-write, commit/rollback)
- **Imports fail-closed & construction par lot** : `GraphBuilder` (validation
  globale différée), readers node-link JSON et GraphML, classification auto
  des contraintes et imports routés, classification de structure brute
- **Intégration petgraph** (feature `petgraph-compat`) : traits `visit` sur
  `&Graph`, vues non orientées validées (`try_undirected` /
  `try_undirected_compacted`), conversions et projections possédées avec
  `IdMap`
- **Validation, hashs & génération** : `validate_global` / `check_invariants`,
  formes canoniques exactes (`CanonicalForm` / `canonical_form`, graphes non
  pondérés et budgetées), `canonical_hash`, empreintes WL (`wl_fingerprint` /
  `wl_fingerprint_fast`), génération aléatoire fail-closed
  (`try_random_multitree`), fermeture transitive incrémentale
  (`try_rebuild_closure`), mutation du payload atomique et validée globalement
  avec un callback de copie profonde indépendant explicite, préservant la
  fermeture (`Graph::update_payload`, chantier A3-3)
- **Helpers de domaine** : `status`/`backprop`, `sort_children`, module `date`
  derrière la feature optionnelle `dates`, combinateur `DateRooted<C>` (la
  règle grit-rs « les nœuds de date restent des racines », optionnelle)
- **Fondement scientifique** : chaque algorithme cite sa source dans son
  commentaire de doc ; bibliographie complète et vérifiée (liens) dans
  [docs/references.md](docs/references.md)

**Contrat des hash :** `canonical_form` retourne une forme exacte pour un graphe
orienté non pondéré coloré par `NodeData::label_hash` ; comparer les formes
pour l'égalité exacte de cette représentation. `canonical_hash` retourne un
`Result<u64>` et peut toujours collisionner ou varier entre toolchains.
`wl_fingerprint*` sont des diagnostics WL plus rapides, pas des formes
canoniques ni des preuves d'isomorphisme. Les labels hashés peuvent collisionner,
la canonisation a une complexité exponentielle dans le pire cas avec un budget
de travail et un plafond de 2048 nœuds, et aucune de ces valeurs n'est un
identifiant cryptographique ou persistant garanti entre toolchains.

Catalogue API complet : [https://docs.rs/mirt-core](https://docs.rs/mirt-core).

## Documentation

La documentation utilisateur complète (en français) est dans [`docs/`](docs/) —
[guide de démarrage](docs/guide-demarrage.md), [architecture et
contraintes](docs/architecture.md), [catalogue des algorithmes](docs/algorithmes.md),
[exemples](docs/exemples.md), [feuille de route](docs/roadmap.md),
[identité visuelle](docs/branding.md).
Bibliographie scientifique : [docs/references.md](docs/references.md).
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

Pour une construction en masse, `GraphBuilder` accumule nœuds/liens dans un
journal (références avant déclaration autorisées) et ne retourne un graphe
qu'après succès de `validate_global()` — fail-closed, avec des erreurs
structurées portant l'index de l'opération fautive :

```rust
use mirt_core::model::Node;
use mirt_core::GraphBuilder;

let mut b: GraphBuilder = GraphBuilder::new();
b.add_node(Node::new(1, "root"))?;
b.add_node(Node::new(2, "child"))?;
b.link(1, 2); // extrémités pouvant être déclarées plus tard ; vérifié au build()
let g = b.build()?; // Err(BuildError) si le graphe viole les contraintes
```

Pour une entrée sérialisée qui doit aussi satisfaire des règles globales,
utiliser `Graph::deserialize_validated(deserializer)` lorsque
`C: GlobalConstraints`. Cette méthode effectue la même reconstruction serde v2
que `Deserialize`, puis appelle `validate_global()` (contrôles structurels et
`C::check_global`). L'implémentation `Deserialize` existante conserve sa borne
`C: Constraints` pour rester rétrocompatible ; les règles globales
personnalisées sont appliquées par le nouvel helper ou par un appel explicite à
`validate_global()`.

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
vérifiée identique sur 20 000 requêtes aléatoires seedées au runtime
(`check_correctness` imprime le compte de divergences) plus un test
automatisé de 12 000 requêtes (`examples/demos/cidr.rs`), plus le préfixe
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
Les arbres et les forêts sont des cas particuliers de `Multitree` : un arbre
est un multitree connexe avec une seule racine et au plus un parent par nœud,
et une forêt est un multitree dont les composantes sont des arbres — plusieurs
racines sont autorisées, la connexité n'est pas requise. Les chemins uniques
sont garantis entre nœuds *comparables* ; avec plusieurs racines, deux nœuds
peuvent avoir plusieurs ancêtres communs minimaux incomparables — le singulier
`lowest_common_ancestor` renvoie alors celui d'id le plus petit, utilisez
`lowest_common_ancestors` (pluriel) pour l'ensemble. Utilissez `Graph<Dag>` pour un graphe acyclique général où les diamants (fusions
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

Les changements cassants entre versions sont documentés version par version
dans [CHANGELOG.fr.md](CHANGELOG.fr.md) — voir les entrées « Modifié
(breaking) », qui incluent les notes de migration de 0.1.0 à 0.18.0.

## Performance & CI

- **Construction par lot avec `GraphBuilder`** (fail-closed) : accumule
  nœuds/liens dans un journal (références avant déclaration autorisées) et
  ne retourne un graphe qu'après succès de `validate_global()` — un graphe
  invalide n'est jamais exposé. Cela reporte la validation stricte par lien
  (~35,8 µs/lien, mesure v0.7.1 : checks de reachabilité locaux, sans clone
  par lien ; mesure courante documentée ~4,5 µs/lien, voir `src/constraints.rs`)
  à une seule passe globale. Sur un DAG dense n=1000, le builder est
  indépendant de l'ordre (~15 ms), alors que le lien-par-lien checked oscille
  de 5,6 ms (ordre forward) à **856 ms** (ordre inverse) — voir
  [docs/benchmarks.fr.md](docs/benchmarks.fr.md) : privilégiez le builder pour
  les imports en masse, gardez `link()` incrémental pour les éditions
  ponctuelles ou en ordre forward.
- Build+ops DAG n=1000 en wall (hyperfine, même entrée que petgraph/daggy) :
  **665 ms → 39–57 ms** entre v0.6.0 et v0.7.0 (petgraph 10,1 ms, daggy 10,3 ms
  — historique wiki).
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
| Payload de nœud | générique `N: NodeData` (wrapper intégré `PayloadNode<T>` ou struct perso) | `N` générique aussi |
| Algorithmes intégrés | LCA / LCA pluriel, dominateurs, Dijkstra/A*, formes canoniques et empreintes WL, meld, génération aléatoire, diff/duplication de sous-arbres | catalogue d'algorithmes plus vaste (flot max, couplages, SCC, …) |
| Pont écosystème | `petgraph-compat` : traits `visit` supportés + conversions/projections possédées avec `IdMap` | natif, mature |
| Usage typique | structures hiérarchiques à contraintes fortes, arbres temporels (généalogie, phylogénie, chronologies) | graphes d'usage général |

## Payloads génériques, poids, petgraph (v0.4.0)

Cas courant : aucun impl `NodeData` à écrire, `PayloadNode<T>` stocke l'id et
votre payload — les listes d'adjacence vivent dans le graphe lui-même
(chantier A2, `Graph::adj`), lisibles via `Graph::children(id)` /
`Graph::parents(id)` — donc `Graph<Multitree, PayloadNode<MonData>, f64>`
fonctionne directement. Les poids vivent sur les liens (`link_weighted`) et
alimentent `dijkstra`/`astar` :

```rust
use mirt_core::model::{Graph, PayloadNode};
use mirt_core::Multitree;

let mut g: Graph<Multitree, PayloadNode<String>, f64> = Graph::new();
g.add_node(PayloadNode::new(1, "root".to_string()));
g.add_node(PayloadNode::new(2, "child".to_string()));
g.link_weighted(1, 2, 3.0)?;
// g.get(2)?.payload() == "child" ; adjacence lisible via g.parents(2)/g.children(2)
```

Pour une structure mémoire sur mesure ou un embarquement sans surcoût,
implémentez `NodeData` directement sur votre struct — depuis le chantier A2 le
trait est réduit à des hooks d'identité et de labelling (`id`, `set_id`,
`is_date_node`, `label_hash`) ; l'adjacence n'est jamais portée par le payload :

```rust
use mirt_core::model::{Graph, NodeData, NodeId};
use mirt_core::Multitree;

#[derive(Clone)]
struct Task { id: NodeId, title: String }
// impl NodeData for Task { fn id(&self) -> NodeId { self.id } … }

let mut g: Graph<Multitree, Task, f64> = Graph::new();
// g.add_node(...); g.link_weighted(1, 2, 3.0)?;
// let sp = g.dijkstra(1, Some(2), |a, b| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY));
// let idom = g.immediate_dominators(1);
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
