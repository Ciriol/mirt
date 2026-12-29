# Tâche {{TASK_ID}} — C5 : garde self-loop dans le trait `Constraints::check_link` (arbitrage mainteneur)

Tu travailles dans un worktree Git dédié (branche `agent/batch-{{TASK_ID}}`)
du dépôt mirt-core (bibliothèque Rust de multitarbres/DAG, MSRV 1.89, SemVer
strict). Mission strictement locale : ne commit rien, ne push rien
(l'orchestrateur commit pour revue humaine via MR), aucun secret, pas de
réseau, et **ne touche pas au vault clin** (~/Documents/Vaults-clin).

## Constats de départ (vérifiés par l'orchestrateur, session 2026-12-29)

- `Graph::validate_new_link` (src/model.rs:2490) et `Graph::link_weighted`
  (:2532) rejettent `origin == dest` avec `LinkError::SelfLoop` AVANT
  d'appeler `C::check_link` — dans les « basic sanity checks toujours
  effectués même sous `unchecked` ».
- MAIS `Multitree::check_link` (src/constraints.rs, impl ~:129) et
  `Dag::check_link` (~:184) ne testent PAS `origin == dest` : comme
  `reaches(a, a)` retourne faux (src/model.rs:806), un appel DIRECT au trait
  sur un self-loop retourne `Ok(())` — contraire à la rustdoc de `Multitree`
  qui annonce « no self-loops, no cycles, no diamonds ».
- Sites d'appel de `check_link` dans le crate : src/model.rs:2511 et :2556
  (tous deux précédés de la garde API SelfLoop) et src/constraints.rs:278
  (délégation `DateRooted`). Aucun autre.
- C5 (note vault 119) n'est donc PAS un bug API : c'est du defense-in-depth
  dans le trait, arbitré par le mainteneur le 2026-12-29.

## Autorisation explicite (arbitrage mainteneur 2026-12-29, note vault 125)

Le changement de comportement des appels DIRECTS au trait
(`check_link(g, a, a)` : `Ok(())` → `Err(LinkError::SelfLoop)`) est
INTENTIONNEL et autorisé : il aligne le trait sur son contrat documenté.
Le comportement de l'API publique (`validate_new_link`, `link`,
`link_weighted`, builder, readers) ne change PAS (leurs gardes précèdent).
C'est un breaking comportemental mineur sur la surface trait, à documenter
au CHANGELOG par l'orchestrateur (train 0.18.0) — toi tu ne touches pas au
CHANGELOG. Si tu estimes qu'un autre consommateur est sensibilisé, signale-le
dans ta réponse SANS bloquer ni élargir le périmètre.

## Mesures de référence (baseline du lot 1 `c5-perf-avant`, master `cf26f1c`, protocole Criterion `--warm-up-time 2 --measurement-time 5 --sample-size 20`, filtre `'validate_new_link'` qui matche 5 benches)

| Bench | Mean AVANT |
|---|---|
| `validate_new_link (n=600, p=0.05)` | 11,739 µs |
| `closure: validate_new_link, dormant closure (n=1000 DAG)` | 56,222 µs |
| `closure: validate_new_link, fresh closure (n=1000 DAG)` | 117,93 ns |
| `builder: validate_new_link after deferred build (n=1000 DAG)` | 56,301 µs |
| `builder: validate_new_link after eager build (n=1000 DAG)` | 113,37 ns |

Rapport complet : `/home/ciriol/.cache/mirt-batch-c5/avant/runs/c5-perf-avant/answer.md`.
La garde O(1) doit être invisible dans le bruit machine (|Δ| < 10 %,
notes vault 66/80) — la comparaison chiffrée est faite par le lot 3, pas par
toi.

## Mission (périmètre STRICT : src/constraints.rs + nouveau fichier de tests)

### 1. Garde dans les deux implémentations (src/constraints.rs)

En TOUTE PREMIÈRE instruction du corps de `Multitree::check_link` ET de
`Dag::check_link`, ajoute :

```rust
// Defense-in-depth (C5, note vault 125, arbitrage mainteneur 2026-12-29) :
// les gardes API (validate_new_link / link_weighted) rejettent déjà
// origin == dest avec LinkError::SelfLoop avant d'appeler check_link ;
// cette garde aligne le trait sur son contrat documenté (« no self-loops »)
// pour tout appelant direct de check_link. Coût O(1).
if origin == dest {
    return Err(LinkError::SelfLoop);
}
```

(`Ix: IndexType` exige `Eq` — la comparaison compile telle quelle ;
`LinkError` est déjà importé dans constraints.rs.)

`DateRooted<C>::check_link` délègue à `C::check_link` APRÈS sa règle date :
il hérite donc de la garde — ne le modifie pas structurellement (voir rustdoc
ci-dessous).

### 2. Rustdoc alignée (src/constraints.rs uniquement)

- Trait `Constraints::check_link`, section `# Errors` : ajouter `SelfLoop`
  à la liste (« The first violated constraint as a `LinkError` (`SelfLoop`,
  `Cycle`, `Diamond`, …) »).
- Impl `Multitree::check_link` : documenter que le self-loop est rejeté en
  premier (O(1)) ; section `# Errors` → `LinkError::SelfLoop`, `Cycle`,
  `Diamond`. Section `# Complexity` : mentionner le coût O(1) ajouté.
- Impl `Dag::check_link` : idem (`SelfLoop`, `Cycle`).
- Struct `Multitree` (doc « no self-loops, no cycles, no diamonds ») : ajouter
  une phrase précisant que la garde self-loop est désormais appliquée aussi
  au niveau du trait (defense-in-depth derrière les gardes API).
- Impl `DateRooted<C>::check_link` : documenter l'ORDRE des checks — règle
  date d'abord (`CannotUnrootDateNode` gagne sur un self-loop dont la
  destination est un nœud date), puis délégation à `C::check_link` (qui
  rejette `SelfLoop`).

### 3. Tests d'intégration — NOUVEAU fichier `tests/c5_check_link_selfloop.rs`

API publique uniquement. Imports :
`use mirt_core::constraints::{Constraints, Dag, DateRooted, Multitree};`
et `use mirt_core::model::{Graph, LinkError, Node};`.

Cinq tests (noms imposés) :

1. `multitree_check_link_rejects_self_loop` — graphe
   `Graph<Multitree, Node, ()>` vide puis avec le nœud 7 :
   `<Multitree as Constraints>::check_link(&g, 7, 7)` doit retourner
   `Err(LinkError::SelfLoop)` (y compris pour un id absent du graphe : la
   garde ne fait aucun lookup). Utilise `matches!` ou `assert!(matches!(...))`.
2. `dag_check_link_rejects_self_loop` — idem avec `Dag`.
3. `date_rooted_self_loop_order` — `Graph<DateRooted<Multitree>, Node, ()>`
   avec un nœud date `d` (`Node::new(d, "2026-12-29")` — `is_date_node` vrai
   pour un YYYY-MM-DD strict) et un nœud non-date `x` :
   `check_link(&g, d, d)` → `Err(LinkError::CannotUnrootDateNode)` (la règle
   date précède la délégation) ; `check_link(&g, x, x)` →
   `Err(LinkError::SelfLoop)` (garde héritée du set wrapé).
4. `check_link_valid_and_cycle_paths_unchanged` — graphe `Multitree` nœuds
   1,2,3 avec lien 1→2 (`g.link(1, 2).unwrap()`) :
   `check_link(&g, 2, 3)` → `Ok(())` ; `check_link(&g, 1, 3)` → `Ok(())`
   (pas de diamant) ; `check_link(&g, 3, 1)` → `Err(LinkError::Cycle)`.
   Vérifie en lisant le code que ces attendus correspondent bien au
   comportement actuel ; si divergence, décris-la au lieu d'inventer.
5. `api_self_loop_guard_unchanged` — sur un graphe contenant le nœud 7 :
   `g.validate_new_link(7, 7)` → `Err(LinkError::SelfLoop)` et
   `g.clone().link(7, 7)` → `Err(LinkError::SelfLoop)` (comportement API
   inchangé ; l'ordre NodeNotFound → SelfLoop de validate_new_link impose
   que le nœud existe).

Doc comment sur chaque test : ce qu'il épingle et pourquoi (anti-dérive :
la suppression de la garde doit faire échouer les tests 1-3).

## Vérifications obligatoires (toutes doivent passer)

- `cargo fmt` puis `cargo fmt --check`
- `cargo clippy --all-targets --all-features -- -D warnings`
- `cargo test --test c5_check_link_selfloop` (5/5 verts)
- `cargo test` (config défaut) — 0 échec
- `cargo test --features dates,node-link-json,graphml,petgraph-compat`
- `cargo +1.89.0 test` (MSRV 1.89)
- `cargo bench --bench bench --no-run` (les benches compilent toujours)

## Contraintes strictes

- Fichiers autorisés : `src/constraints.rs` (garde + rustdoc) et
  `tests/c5_check_link_selfloop.rs` (nouveau). **Aucun autre fichier** :
  pas de CHANGELOG (orchestrateur), pas de Cargo.toml, pas de .vibe/, pas
  d'autre module.
- N'ajoute aucune dépendance. Ne touche pas au vault clin.
- Si un comportement observé contredit la spec, décris-le dans ta réponse
  au lieu de changer la spec.

## Réponse finale (français)

Diff résumé (fichiers/lignes), résultat de CHAQUE commande de vérification,
et tout point de contrat que tu aurais estimé devoir arbitrer (signale-le,
ne l'élargis pas toi-même).
