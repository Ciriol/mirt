# Exemples 🇫🇷

> 🇫🇷 **Français** · 🇬🇧 [English](../README.md) · retour à l'[index](README.md)

## Arbre généalogique exécutable — `examples/genealogy.rs`

```text
cargo run --example genealogy --features petgraph-compat
```

Construit une petite famille (deux parents par enfant — toujours un multitree
valide, pas de diamant), interroge LCA / ancêtres / statuts, propage une
complétion avec `backprop`, et exporte le graphe en **DOT Graphviz** via
petgraph (`Dot::with_attr_getters`, labels = noms des nœuds) :

```text
cargo run --example genealogy --features petgraph-compat | dot -Tsvg > famille.svg
```

## Contraintes : strict, DAG, nœuds date

```rust
use mirt_core::constraints::{Dag, DateRooted, Multitree};
use mirt_core::model::{Graph, LinkError, Node};

// strict (défaut) : un diamant est rejeté
let mut g: Graph<Multitree> = Graph::new();
// g.link(1,2); g.link(1,3); g.link(2,4);
// assert_eq!(g.link(3, 4), Err(LinkError::Diamond));

// DAG : le diamant passe, le cycle reste interdit
let mut dag: Graph<Dag> = Graph::new();

// règle grit-rs opt-in : un nœud nommé YYYY-MM-DD ne peut pas recevoir de parent
let mut dated: Graph<DateRooted<Multitree>> = Graph::new();
dated.add_node(Node::new(1, "2026-12-15"));
dated.add_node(Node::new(2, "tâche"));
assert_eq!(dated.link(2, 1), Err(LinkError::CannotUnrootDateNode));
```

## Payload personnalisé + poids + plus courts chemins

Voir le test d'intégration complet :
[`tests/generic_payload.rs`](../tests/generic_payload.rs)
(`Graph<Multitree, Task, f64>` avec `link_weighted`, `dijkstra`, LCA).

```rust
// poids d'arêtes + dijkstra sur le payload par défaut
let mut g: Graph<Multitree, Node, f64> = Graph::new();
// g.link_weighted(1, 2, 3.0)?;
// let sp = g.dijkstra(1, Some(2), |a, b| g.edge_weight(a, b).copied().unwrap_or(f64::INFINITY));
// sp.path_to(2);
```

## petgraph-compat : algorithmes petgraph sur un multitree

```rust
// cargo build --features petgraph-compat
// use petgraph::algo::toposort;
// let order = toposort(&g, None).unwrap();
```

## Import d'un vault markdown (liens [[wikilinks]])

```text
cargo run --example vault_import -- ~/Documents/Vaults-clin/mirt\ Vault --svg docs/assets/vault-mirt.svg
```

Chaque note `.md` devient un nœud, chaque `[[lien]]` une arête dans un
`Graph<Dag>` (les vaults ont des cycles A↔B). Stats agrégées uniquement :
notes, liens gardés/cycliques ignorés/dangling, diamants, plus longue chaîne
de références (`dag_longest_path`). Option `--entropy` : entropies de degrés
et taux d'entropie de marche aléatoire (module `entropy`, v0.8.0).

## Plan de tâches daté — `examples/tasks.rs`

```text
cargo run --example tasks
# écrit docs/assets/tasks.svg
```

Le cas d'usage grit-rs : un nœud date racine un `Graph<DateRooted<Multitree>>`
de tâches/sous-tâches avec statuts de complétion ; requêtes (`backprop`,
ancêtres) + image SVG stylée.

## Arbre phylogénétique (Newick) — `examples/phylo.rs`

```text
cargo run --example phylo
```

Parse une chaîne **Newick** en multitree mirt, interroge MRCA / clades /
profondeur / générations topologiques, et détecte les événements
d'hybridation dans un réseau phylogénétique (`Graph<Dag>` + `has_diamond`).
Deux démos : arbre strict (`Multitree`) et réseau avec hybridation (`Dag`).

## Diagnostic de vault markdown — `examples/vault_health.rs`

```text
cargo run --example vault_health --features petgraph-compat -- <vault>
```

Analyse un vault (Obsidian/Logseq/clin-rs) et rapporte notes orphelines,
wikiliens cassés, notes hub et backlinks — plus un **verdict de contraintes** :
quelle contrainte mirt la structure de liens du vault satisfait, et combien de
liens un import `Graph<Dag>` perdrait silencieusement. Les métriques sont
calculées sur l'ensemble complet des liens parsés (graphe petgraph
`StableGraph` pleine fidélité), pas sur un graphe contraint.

## TUI interactif — `examples/tui.rs`

```text
cargo run --example tui                          # TUI interactif (démo tasks)
cargo run --example tui -- --demo genealogy     # démo arbre généalogique
cargo run --example tui -- --shot out.png       # snapshot PNG headless (CI)
```

Explorateur de multitree en terminal (ratatui + crossterm, dev-dependencies
uniquement — la bibliothèque reste headless).

## Banc de charge hyperfine — `examples/bench_graph.rs`

```text
cargo build --release --example bench_graph
hyperfine -N -w 1 -r 5 -L n 100,300,1000 './target/release/examples/bench_graph {n} i64'
```

Binaire de workload pour [hyperfine](https://github.com/sharkdp/hyperfine) :
construit un arbre binaire complet de `n` nœuds, exécute 100k requêtes LCA
puis un `canonical_hash_fast`, et imprime les temps par phase. Sert aux
baselines de `docs/benchmarks.md` (comparaison des types d'id `Ix`, etc.).

## Démo v0.15.0 : builder, validation globale, transactions — `examples/builder_demo.rs`

```text
cargo run --example builder_demo
```

Trois démos des APIs v0.15.0 : construction par lot `GraphBuilder<Dag>`
(références avant déclaration, `build()` fail-closed + `validate_global`),
rejet fail-closed d'un diamant sous `Multitree` (`BuildError` avec témoin),
et transaction atomique (cycle rejeté → rollback, puis `add_node` + `link` +
`commit_with(validate_global)`).

## Harnais de benchmark cross-librairies — `examples/crosslib/`

Comparaisons hyperfine de mirt-core contre petgraph (vec + StableGraph),
rustworkx et networkx sur **graphes et workloads identiques** — même
générateur (xorshift64 seed=42) implémenté en Rust et en Python, checksums
fonctionnels vérifiés entre bibliothèques avant de comparer les temps.
Méthode complète, commandes et caveats :
[`examples/crosslib/README.fr.md`](../examples/crosslib/README.fr.md).
Résultats publiés sur le wiki (page Benchmarks).

## Notebook d'exemples rejouables — `binder/exemples.ipynb`

Notebook Jupyter (kernel **Rust/evcxr**) avec **code et graphes SVG inline
rejouables** : DAG de tâches, contraintes `Multitree` vs `Dag` (diamant /
cycle), requêtes (LCA pluriel, ancêtres, plus long chemin surligné en rouge),
entropie de degrés + générateur `random_dag` seedé, exports `to_dot()` /
`to_node_link_json()`. Le rendu SVG est fait par un petit moteur maison
(layout par générations topologiques, wrapper `Viz` + `evcxr_display()`) —
**zéro dépendance** (pas de graphviz ni matplotlib).

- Dans une session [Binder](https://mybinder.org/v2/gh/Ciriol/mirt/HEAD?urlpath=lab/tree/binder/demo.ipynb) : ouvrir `binder/exemples.ipynb` puis
  *Run All* — la 1re cellule (`:dep mirt-core = { path = ... }`) compile
  mirt-core (~1-3 min), les suivantes sont rapides ; chaque cellule se
  relance individuellement après modification.
- En local avec Docker :
  `docker build -f binder/Dockerfile -t mirt-demo .` puis
  `docker run --rm -p 127.0.0.1:8888:8888 mirt-demo jupyter lab --ip=0.0.0.0 --no-browser --IdentityProvider.token=''`
  → http://127.0.0.1:8888/lab → `binder/exemples.ipynb`.
- Les exports d'exécution vont dans `binder/out/` (gitignoré).

## Réseaux IP : plus longue correspondance de préfixe — `examples/cidr_lpm.rs`

```text
cargo run --example cidr_lpm                     # démo + vérif d'équivalence
cargo run --release --example cidr_lpm -- --bench 100000
cargo run --example cidr_lpm -- --dot arbre.dot  # export DOT de l'arbre
```

Une table de routage CIDR modélisée en **arbre d'inclusion de préfixes**
sur `Graph<Multitree>` (payload personnalisé `PrefixNode` implémentant
`NodeData`, logique partagée dans `examples/demos/cidr.rs`) : le parent
d'un préfixe est le plus long préfixe qui le contient, la route par défaut
`0.0.0.0/0` est la racine. L'inclusion de préfixes étant *laminaire*
(deux préfixes sont disjoints ou imbriqués), le résultat est un arbre
strict — un `Multitree` valide.

- **LPM par descente d'arbre** (O(profondeur), profondeur ≤ 32) vs **scan
  naïf** (O(n)) : équivalence vérifiée par le test automatisé
  `lpm_tree_matches_naive_on_random_tables` (12 000 requêtes sur 3 tables
  seedées, avec `assert_eq`) et par le check runtime de la démo
  `check_correctness` (20 000 requêtes seedées, compte de divergences
  imprimé) ; speedup mesuré en release :
  ~2x à 1 000 préfixes, ~10x à 10 000.
- **Helpers de données** : `FromStr` pour les littéraux CIDR
  (`"10.1.2.0/24".parse::<Prefix>()`, bits hôte mis à zéro ; IP nue =
  route hôte `/32`), `Prefix::host(addr)`, anatomie de subnet
  (`broadcast`, `wildcard` — masque ACL Cisco, `first_host`/`last_host`,
  itérateur `hosts()`, `host_count()` avec cas limites `/31` RFC 3021 et
  `/32`) et découpage paresseux `subnets(new_len)` (ex. `/24` → quatre
  `/26`), ainsi que `summarize()` — **summary route** : plus petit préfixe
  couvrant tout un ensemble (agrégation de routes, ex. `10.1.0.0/16` +
  `10.2.0.0/16` → `10.0.0.0/14`), testé comme plus petit préfixe couvrant
  sur des ensembles aléatoires seedés. La table synthétique de la démo est
  écrite en littéraux CIDR parsés, et une section « Subnet helpers » les
  montre en action.
- **Préfixe commun couvrant le plus profond** de deux hôtes via
  `lowest_common_ancestor` sur des routes hôtes `/32` insérées en feuilles
  (`common_cover`) — l'arbre encode l'inclusion comme ascendance.
- La descente s'appuie sur la propriété laminaire : les enfants d'un nœud
  sont deux à deux disjoints, donc au plus un enfant contient l'IP requêtée.
- Limite documentée (`docs/domaines.md`) : la topologie IP *physique*
  (liens redondants, boucles) est cyclique → routeur d'import vers petgraph
  `StableGraph` ; mirt couvre les projections acycliques.

## Lignée d'algorithme génétique OneMax — `examples/onemax_lineage.rs`

```text
cargo run --example onemax_lineage --all-features
```

Le benchmark GA canonique **OneMax** (maximiser les bits à 1 d'une chaîne de
L=8) modélisé en DAG avec mirt-core : chaque individu est un nœud
(`PayloadNode<OneMaxGenome>`), chaque lien une relation parent → enfant
pondérée par le coût d'évaluation de l'enfant ; les croisements (deux
parents) créent des diamants → `Graph<Dag>`, pas un `Multitree` strict.
Démontre les patrons de construction v0.15.0 : `GraphBuilder` (population
initiale, fail-closed) et `Graph::transaction()` (opérateurs de croisement /
mutation atomiques, clone-on-write avec rollback). Logique partagée dans
`examples/demos/onemax.rs`.

## Banc de référence `topological_order` — `examples/bench_topological_order.rs`

```text
cargo run --example bench_topological_order -- antichain 10000 20
cargo run --example bench_topological_order -- chain 10000 20
cargo run --example bench_topological_order -- random 10000 20
```

Banc de référence pour `Graph::topological_order` (Kahn) : formes
`antichain` / `chain` / `random` (DAG seedé xorshift64), impression de
`per_call` (temps moyen par appel), `first5` (5 premiers ids émis), `acc`
(checksum **sensible à l'ordre** : Σ (position+1)×(id+1)) et `valid`
(auto-vérification que chaque nœud précède ses enfants). Sert de référence
avant/après pour toute modification de l'algorithme : `first5`/`acc`
détectent un changement d'ordre d'émission, `valid` garantit la correction.
