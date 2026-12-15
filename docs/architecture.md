# Architecture et contraintes 🇫🇷

> 🇫🇷 **Français** · 🇬🇧 [English](../README.md) · retour à l'[index](README.md)
> À jour v0.5.1 (2026-12-15).

## `Graph<C: Constraints = Multitree, N = Node, E = (), Ix: IndexType = i64>` (v0.6.0)

Quatre axes de généricité :

- **type d'id de nœud** `Ix: IndexType` (v0.6.0, défaut `i64`) — implémenté pour
  `u16, u32, u64, usize, i16, i32, i64` (`src/index.rs`). Les petits types
  unsigned sont ~12 % plus rapides sur les workloads hashés (cache) :
  `Graph<Multitree, Node<u32>, (), u32>`. La monomorphisation rend le coût du
  type nul en CPU (vérifié par benchmark hyperfine).

- **contraintes** `C` (`src/constraints.rs`) — voir ci-dessous ;
- **payload de nœud** `N: NodeData` — le trait expose `id`/`parents`/`children`
  plus les mutateurs `add_parent`/`add_child`/`remove_*`/`clear_links` et les
  hooks `is_date_node`/`label_hash` ; `link`/`unlink` ne passent que par ces
  mutateurs, donc la validation contrainte reste maître de tout changement
  structurel ;
- **poids d'arête** `E` (défaut `()`) : stockés dans `Graph.weights`, posés
  via `link_weighted`, lus via `edge_weight`, supprimés par `unlink`, préservés
  par `filter`/`induced_subtree`/`transitive_reduction`.

## Jeux de contraintes

- **`Multitree`** (défaut) : pas de self-loop, pas de cycle, pas de diamant —
  purement structurel. Implémente le marqueur `UniquePath`.
- **`Dag`** : acyclicité seule, diamants autorisés (historique façon criss-cross).
- **`DateRooted<C>`** (v0.5.0, opt-in) : ajoute par-dessus `C` la règle grit-rs
  « un nœud de date (`NodeData::is_date_node` → `true`) ne peut pas recevoir de
  parent » — pour le `Node` par défaut, un nom en `YYYY-MM-DD` strict.
  `Graph<DateRooted<Multitree>>` = comportement ≤ 0.4.0.

`validate_new_link`/`link` délèguent les vérifications à `C::check_link`, qui
reçoit le graphe avec l'arête tentative **plus les extrémités** depuis la v0.5.0 :

```rust
fn check_link<G: Constraints, N: NodeData, E>(
    g: &Graph<G, N, E>,
    origin: NodeId,
    dest: NodeId,
) -> Result<(), LinkError>;
```

Le graphe est générique sur `G` pour que les combinateurs (ex. `DateRooted`)
puissent déléguer au jeu enveloppé. Coût nul : monomorphisation statique.

## Bornes `UniquePath`

`lowest_common_ancestor` (singulier), `meld` et `check_invariants` exigent
`where C: UniquePath` : l'unicité de chemin est ce qui rend le LCA unique et le
meld bien défini (Kirsh, CHI'94 ; Demaine et al.). `paths_between`,
`transitive_reduction`, `duplicate_subtree` restent disponibles pour tout `C`.

## LCA en DAG général

`lowest_common_ancestors(a, b) -> Vec<NodeId>` (pluriel) existe pour tout `C` :
ancêtres communs minimaux. En multitree strict, c'est le LCA singulier ; en
DAG général, plusieurs LCA incomparables sont possibles — la dichotomie
stricte/générale est formalisée par arXiv:2511.07965.

## Encapsulation (depuis la 0.3.0)

`Graph.nodes` est **privé** : les invariants ne peuvent plus être violés par
mutation directe de la map. Lecture via `nodes()` ; écriture uniquement via
`link`/`unlink`/`add_node` (validés).
