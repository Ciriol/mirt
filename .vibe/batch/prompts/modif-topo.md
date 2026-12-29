# Tâche {{TASK_ID}} — aligner `topological_order` sur son contrat documenté (BinaryHeap)

Tu travailles dans un worktree Git dédié (branche `agent/batch-{{TASK_ID}}`)
du dépôt mirt-core (bibliothèque Rust de multitartres/DAG, MSRV 1.89, SemVer
strict). Ce worktree est basé sur une branche qui contient DÉJÀ
`examples/bench_topological_order.rs` (bench de référence : ne pas le
modifier). Mission strictement locale : ne commit rien, ne push rien
(l'orchestrateur commit pour revue humaine via MR), aucun secret, pas de
réseau, et **ne touche pas au vault clin** (~/Documents/Vaults-clin) —
l'orchestrateur consolide les notes vault lui-même.

## Constats de départ (vérifiés par l'orchestrateur)

Dans `Graph::topological_order` (src/model.rs, ~ligne 1599, Kahn) :

- la file est triée (`queue.sort_unstable()`) puis émise avec `queue.pop()`
  qui prend le DERNIER élément = id max → tie-break DESCENDANT, alors que la
  rustdoc promet « ties broken by ascending id » ;
- le `queue.sort_unstable()` est refait À CHAQUE itération de la boucle
  while → coût super-linéaire dans le pire cas (graphe large), alors que la
  rustdoc annonce « O(V + E) » ;
- mesures de référence (release, per_call médian, baseline du lot 1 en
  reps=5 — rapport complet à lire :
  `/home/ciriol/.cache/mirt-batch-topo/avant/runs/topo-perf-avant/answer.md`) :
  antichain n=4000 ≈ 4,38 ms (first5=[3999, 3998, 3997, 3996, 3995],
  acc=53373340000) contre chain n=4000 ≈ 858 µs (first5=[0,1,2,3,4],
  acc=106706670000).

## Mission (périmètre STRICT : uniquement `topological_order`, ses tests, sa rustdoc)

Remplace la file `Vec` triée à chaque tour par un
`std::collections::BinaryHeap<std::cmp::Reverse<Ix>>` (min-heap sur l'id) :

- seed : les nœuds de degré entrant 0 (depuis `self.indeg_map()`, helper
  `pub(crate)` dans src/traversal.rs — réutilise-le tel quel) ;
- émission : `heap.pop()` → plus PETIT id d'abord (tie-break ASCENDANT,
  conforme à la rustdoc) ;
- pour chaque nœud émis, décrémenter les degrés entrants de ses enfants avec
  la MÊME logique qu'actuellement (saturating_sub, remove du map quand le
  nœud est queued, `None => false` pour ne jamais re-queue) et pousser dans
  le heap ceux qui passent à 0 ;
- conserver le comportement sur graphe incohérent : les nœuds restants dans
  la map (cycles) sont appended à la fin en ordre ascendant, chaque nœud
  apparaît exactement une fois, terminaison garantie ;
- complexité résultante O((V + E) log V) — si tu estimes que la mention
  « O(V + E) » de la rustdoc doit être ajustée, propose-le dans ta réponse
  (tu peux ajuster ce commentaire de complexité, mais NE change pas le
  contrat « ties broken by ascending id » qui reste la cible).

`lexicographical_topological_sort` (même fichier) utilise déjà un pattern
`BinaryHeap<(Reverse<K>, Ix)>` : inspire-t'en pour le style.

## Autorisation explicite (arbitrage mainteneur)

Le changement d'ordre d'émission sur égalité (descendant → ascendant) est
INTENTIONNEL et autorisé : il aligne le code sur la rustdoc existante
(bug fix, pas un breaking change SemVer — la doc faisait déjà contrat).
Si tu estimes qu'un consommateur est sensibilisé à l'ordre, signale-le dans
ta réponse finale SANS bloquer ni élargir le périmètre.

## Tests

- Ajoute un test qui ÉPINGLE l'ordre d'émission multi-racines : graphe avec
  racines {1, 2} et enfant 3 (liens 1→3, 2→3) → `topological_order()` doit
  rendre `[1, 2, 3]`. Ne trie PAS le résultat avant comparaison. Place-le
  selon les conventions locales (module de tests de src/model.rs ou
  tests/model.rs).
- Les tests existants qui comparent des ordres TRIÉS avant comparaison
  doivent rester verts ; les tests de déterminisme same-seed de
  src/random.rs aussi.

## Vérifications obligatoires (toutes doivent passer)

- `cargo fmt` puis `cargo fmt --check`
- `cargo clippy --all-targets --all-features -- -D warnings`
- `cargo test` (config défaut)
- `cargo test --features dates,node-link-json,graphml,petgraph-compat`
- `cargo +1.89.0 test` (MSRV 1.89)
- Sanity bench : `cargo build --release --example bench_topological_order`
  puis `./target/release/examples/bench_topological_order antichain 4000 5`
  et `./target/release/examples/bench_topological_order chain 4000 5` —
  le per_call antichain doit fortement baisser vs ~4,38 ms de référence,
  `first5` antichain doit devenir ascendant `[0, 1, 2, 3, 4]` (et `acc`
  changer), `valid=true` partout, et sur `chain` `first5` reste
  `[0, 1, 2, 3, 4]` avec `acc` IDENTIQUE à la baseline reps=5
  (n=4000 → acc=106706670000 ; l'ordre d'une chaîne est unique).

## Réponse finale (français)

Diff résumé (fichiers/lignes), choix d'implémentation, résultat de CHAQUE
commande de vérification ci-dessus, chiffres bench sanity (per_call,
first5, acc, valid), et tout point de contrat que tu aurais estimé devoir
arbitrer (signale-le, ne l'élargis pas toi-même).
