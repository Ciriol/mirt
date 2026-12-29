# Feature — PayloadNode<T> générique (issue #82, point 1) — {{TARGET}}

Contexte : tu es l'agent refactor de mirt-core (conventions AGENTS.md dans tes instructions). Tu travailles en mode write dans un worktree dédié sur branche `agent/batch-feat-payload-node`.

## Mission

L'issue #82 demande un wrapper générique pour éviter que chaque payload utilisateur doive posséder et gérer ses vecteurs d'adjacence :

```rust
struct Task { id: NodeId, parents: Vec<NodeId>, children: Vec<NodeId> } // boilerplate actuel
```

Implémente **`PayloadNode<T, Ix = i64>`** (nom à confirmer/discuter dans la réponse si mieux) qui :

- stocke `id: Ix`, `payload: T`, et les adjacences `parents`/`children` en interne ;
- implémente `NodeData<Ix>` (src/model.rs ~ligne 140 : id, set_id, parents, children, add_parent, add_child, remove_parent, remove_child, clear_links, is_date_node — ce dernier délègue à un trait optionnel ou retourne false, à décider et documenter) ;
- expose des accesseurs sûrs pour `T` (`payload()`, `payload_mut()`, `into_payload()`, `Deref`/`DerefMut` si pertinent) ;
- reste 100 % compatible avec l'API existante : `Node` (payload par défaut) et `Graph<C, N, E, Ix>` ne changent pas de comportement ; aucun breaking change (SemVer strict, MINOR).

## Consignes

- Périmètre : src/model.rs (+ nouveau module si plus propre), tests unitaires dans src/, test d'intégration public dans tests/ si pertinent, rustdoc EN sur tout item public ajouté, entrée CHANGELOG.md + CHANGELOG.fr.md (section Unreleased), README.md/README.fr.md uniquement si la surface publique change.
- MSRV 1.89, pas de dépendance nouvelle, pas de unwrap()/expect() hors tests, `cargo fmt` + `cargo clippy --all-targets --all-features -- -D warnings` + `cargo test --all-features` + `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` doivent être verts.
- Ne committe rien, ne push rien : laisse les modifications dans le working tree pour revue humaine (MR). Ne lis aucune clé API.
- Livrable : résumé en français dans ta réponse finale (design retenu, fichiers touchés, commandes exécutées + résultats, points de vigilance pour la revue).
