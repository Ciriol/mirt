# Benchmarks

> 🇬🇧 [English version](benchmarks.md)

Les micro-benchmarks inline vivent dans `benches/bench.rs` (Criterion,
`cargo bench --bench bench`). L'historique wall-clock cross-bibliothèques
(hyperfine, version par version) est sur le wiki :
[Benchmarks](https://github.com/Ciriol/mirt/wiki/Benchmarks) — le harnais
reproductible derrière ces comparaisons vit dans
[`examples/crosslib/`](../examples/crosslib/README.fr.md) (même graphe,
mêmes workloads, checksums fonctionnels vérifiés entre bibliothèques ;
méthode et caveats documentés dans son README).

Cette page documente l'**impact performance des correctifs de l'audit de
sécurité** (lots A + B, livrés en v0.14.0) et le **follow-up d'optimisation**
(PR #16, mergée le 2026-12-21).

> **Note d'API (Unreleased)** : les tableaux historiques utilisent les anciens
> noms `canonical_hash*` ; leurs équivalents WL actuels sont
> `wl_fingerprint*`. La nouvelle canonisation budgetée `canonical_form` /
> `canonical_hash` n'est pas couverte par ces mesures WL et a une complexité
> exponentielle dans le pire cas.

## Méthode

- Baseline Criterion sauvegardée sur le tag **v0.13.0**
  (`--save-baseline v0130`), puis master mesuré contre elle
  (`--baseline v0130`), **2 runs par version** pour qualifier la dérive machine.
- Flags réduits pour des comparaisons rapides :
  `--warm-up-time 1 --measurement-time 2 --sample-size 30`.
- Même machine que la page wiki (Intel Core i7-4510U @ 2,00 GHz, 4 cœurs
  logiques, 7,7 Gio RAM, Arch Linux, rustc 1.99.0).
- ⚠️ **Machine bruitée** : la dérive entre deux runs identiques atteint
  **±15 %** (ex. `clone graph`, code inchangé). Les deltas **< ~10 % ne sont
  pas fiables** ; seuls les écarts larges et reproductibles sont rapportés
  ci-dessous. Les temps absolus dépendent de ce matériel — ce sont les
  **ratios** qui comptent.

## Impact des correctifs de sécurité (v0.13.0 → v0.14.0, lots A + B)

Les gardes ajoutées par les fixes d'audit (PR #10, #11) coûtent des constantes
mesurables sur les chemins chauds qu'elles touchent — le prix attendu de la
robustesse sur entrées incohérentes (désérialisées sans validation).

### Régressions (reproductibles, ≫ dérive)

| Benchmark | v0.13.0 | v0.14.0 (lot B) | Δ | Cause |
|---|---|---|---|---|
| `dag_longest_path_weighted` (n=500) | 594 µs | 1279 µs | **+115 %** | HashSet O(E) de liens réels construit pour filtrer les poids orphelins (fix #9) |
| `dag_longest_path` / `length` / global (n=500) | 220–690 µs | +25–31 % | **+25–31 %** | garde dangling par arête + reconstruction bornée (fix #9) |
| `depth` (n=1000) | 353 µs | 446 µs | **+26 %** | done-set HashSet par nœud (fix #2) |
| `canonical_hash_fast` (n=1000) | 543 µs | 673 µs | **+24 %** | `topological_order` alourdi + `filter_map` (fix #7) |
| `topological_generations` (n=1000) | 959 µs | 1084 µs | +13 % | done-set (fix #2) |
| `canonical_hash` (n=1000) | 260 ms | 291 ms | +12 % | `filter_map` par round WL (fix #7) |
| `dfs_sequence_hash` (n=1000) | 1281 µs | 1431 µs | +12 % | accès en `get()` (fix #7) |
| `lexicographical_topological_sort` | 538–662 µs | +10–16 % | done-set + append des nœuds de cycle (fix #2) |

### Améliorations

| Benchmark | v0.13.0 | v0.14.0 | Δ | Cause |
|---|---|---|---|---|
| `check_invariants` (n=1000) | 3052 µs | 1992 µs | **-35 %** | réécriture itérative de `has_back_edge` (lot A, #3) |
| `meld` (n=100 + n=100) | 1251 µs | 547–851 µs | **-32…-56 %** | réécriture de la gestion de conflit (lot A, #13) ; magnitude incertaine (bench instable sur cette machine) |

### Non affectés (~0 %)

`validate_new_link` (~35 µs/lien), `paths_between`, `lowest_common_ancestor(s)`,
`is_ancestor`, `remove_node`, exports (`to_dot`, `to_graphml`,
`to_node_link_json`), générateurs `random_*`.

## Follow-up d'optimisation (PR #16, mergée le 2026-12-21)

Récupère l'essentiel du surcoût des gardes **sans affaiblir aucune garantie** —
les 15 tests de régression du lot B passent toujours.

| Benchmark | v0.13.0 | lot B | PR #16 | vs lot B | vs v0.13.0 |
|---|---|---|---|---|---|
| `dag_longest_path_weighted` | 594 µs | 1279 µs | **~258 µs** | **-80 %** | **-57 %** (plus rapide qu'avant les fixes !) |
| `dag_longest_path_length` | 222 µs | 290 µs | 269 µs | -7 % | +21 % |
| `dag_longest_path` (unit cost) | 220 µs | 274 µs | 267 µs | -3 % | +21 % |
| `dag_longest_path` global | 690 µs | 872 µs | 847 µs | -3 % | +23 % |
| `canonical_hash_fast` | 543 µs | 673 µs | 647 µs | -4 % | +19 % |
| `lexicographical_topological_sort` by id | 538 µs | 623 µs | 591 µs | -5 % | +10 % |
| `topological_generations` | 959 µs | 1084 µs | 1047 µs | -3 % | +9 % |
| `dfs_sequence_hash` | 1281 µs | 1431 µs | 1356 µs | -5 % | +6 % |
| `depth` | 353 µs | 446 µs | 452 µs | = | +28 % (non traité) |
| `check_invariants` | 3052 µs | 1992 µs | 1957 µs | = | **-36 %** (gain lot A conservé) |

Ce qui a changé dans la PR #16 :

1. **`dag_longest_path_weighted`** : suppression du HashSet O(E) de liens
   réels. La relaxation parcourt désormais les **liens réels** dans l'ordre
   topologique avec un lookup de poids par lien — les poids orphelins sont
   ignorés *par construction* (fix #9 préservé à l'identique). Même plus
   rapide que la version d'avant les fixes, qui groupait les poids dans une
   HashMap de Vec (allocations).
2. **Reconstruction de chemin** (`dag_longest_path` + weighted) : le
   visited-HashSet est remplacé par un **compteur plafonné à `order.len()`** —
   un chemin simple ne peut pas dépasser le nombre de nœuds, la terminaison
   sur cycle de prédécesseurs est garantie sans allocation. Sur graphe
   incohérent, le parcours peut inclure un nœud répété au lieu de s'arrêter au
   premier repeat (toujours borné) ; graphes valides inchangés.
3. **`topological_order` / `lexicographical_topological_sort`** : l'append des
   nœuds de cycle est **sauté entièrement** quand Kahn a déjà émis tous les
   nœuds (graphes valides) — évite le scan O(V) et les calculs de clé.

## Mise à jour 2026-12-21 — follow-up d'optimisation PR #19 (les deux pistes)

Deux optimisations supplémentaires ont récupéré le surcoût restant des
gardes, **sans affaiblir aucune garantie** (les 15 tests de régression du
lot B passent toujours) :

1. **Suppression du done-set Kahn** (`perf(model)`) : la map `indeg` porte
   elle-même l'état du parcours — un nœud en est retiré dès qu'il est mis en
   file, donc plus besoin de HashSet `done` et l'append des nœuds de cycle
   lit directement la map. La terminaison sur graphes incohérents est
   préservée.
2. **Filtre des phantoms à la sélection de `end`** (`perf(shortest_path)`) :
   le garde dangling par arête dans `dag_longest_path`/`length` est remplacé
   par un filtre O(V) à la sélection de `end` (les valeurs de prédécesseurs
   sont toujours des nœuds réels, donc les chaînes depuis un `end` réel
   restent réelles).

| Benchmark | v0.13.0 | après lot B | après PR #16 | après PR #19 | vs v0.13.0 |
|---|---|---|---|---|---|
| `depth` | 353 µs | 447 µs | 452 µs | 362 µs | **+2,6 %** |
| `canonical_hash_fast` | 543 µs | 644 µs | 550 µs | 550 µs | **+1,1 %** |
| `canonical_hash` | 260 ms | 290 ms | 273 ms | 273 ms | +4,7 % |
| `dfs_sequence_hash` | 1281 µs | 1363 µs | 1313 µs | 1313 µs | +2,6 % |
| `lexicographical` by id / name | 538/662 µs | 608/716 µs | 570/670 µs | 570/670 µs | +1..6 % |
| `topological_generations` | 959 µs | 1055 µs | 1042 µs | ~1000 µs | +4..9 % (bande de bruit) |
| `dag_longest_path` unit cost | 220 µs | 260 µs | 214 µs | ~212–220 µs | **-3..0 %** |
| `dag_longest_path` global | 690 µs | 837 µs | 812 µs | ~652–680 µs | **-2..-6 %** |
| `dag_longest_path_length` | 222 µs | 261 µs | 230 µs | ~216–230 µs | -2..+4 % (bruit) |
| `dag_longest_path_weighted` | 594 µs | 263 µs | 222 µs | ~220 µs | **-63 %** |

Bilan : après la PR #19, **chaque benchmark est au niveau ou en dessous de
la baseline d'avant les fixes** v0.13.0 (dans la bande de bruit ±5 % de cette
machine), sauf `dag_longest_path_weighted` qui est **63 % plus rapide** qu'avant
tout fix.

## Surcoût restant connu (historique — traité par la PR #19)

- **Done-set des traversées Kahn** (`depth` +26 % vs v0.13.0) — la garantie de
  terminaison sur graphes incohérents.
- **Garde dangling par arête** dans `dag_longest_path` /
  `dag_longest_path_length` (+21 % vs v0.13.0) — piste possible : filtrer les
  endpoints fantômes à la sélection de `end` (O(V) lookups) plutôt qu'à chaque
  arête (O(E)) ; les chaînes de prédécesseurs depuis un `end` réel ne
  contiennent que des nœuds réels, la relaxation pourrait donc sauter le
  contrôle par arête.

## Reproduire

```bash
# baseline sur l'ancien tag
git checkout v0.13.0
cargo bench --bench bench -- --save-baseline v0130 \
  --warm-up-time 1 --measurement-time 2 --sample-size 30

# comparer une révision plus récente contre elle
git checkout master
cargo bench --bench bench -- --baseline v0130 \
  --warm-up-time 1 --measurement-time 2 --sample-size 30
```

Criterion stocke les estimations par benchmark dans
`target/criterion/<bench>/new/estimates.json` et
`<baseline>/estimates.json` — comparer les champs `mean.point_estimate`
(par ex. avec `jq`).

## Baseline de la politique de closure (phase 0, 2026-12-21)

Baseline de caractérisation de la closure transitive incrémentale
(`desc`/`anc`/`closure_valid`), mesurée sur la branche
`test/closure-characterization` avant les chantiers builder / validation
globale (note de vault 68). Benches : `cargo bench -- closure` (préfixe
`closure:` dans `benches/bench.rs`), features par défaut vs
`--features unchecked`. Même machine bruitée que ci-dessus — seuls les grands
ratios sont significatifs.

| Benchmark (DAG n=1000) | défaut (checked) | `--features unchecked` |
|---|---|---|
| build lien par lien, ordre forward | 888 µs | 806 µs |
| build lien par lien, **ordre inverse** | **82 ms** | 854 µs |
| `try_rebuild_closure()` (DAG aléatoire p=0.03) | 176 ms | 179 ms |
| `validate_new_link`, closure dormante | 22,8 µs | 23,1 µs |
| `validate_new_link`, closure fraîche | **119 ns** | 117 ns |
| `is_ancestor`, closure dormante vs fraîche | 23,1 µs vs 23,0 µs | 22,7 µs vs 23,0 µs |

Constats :

- **Le seul consommateur de la closure est la validation de lien**
  (`Constraints::check_link` via `reaches()`) ; les requêtes publiques comme
  `is_ancestor` utilisent toujours un BFS à la volée (`reachable()`) et ne
  bénéficient **pas** d'une closure fraîche (temps identiques ci-dessus).
- Une closure fraîche rend `validate_new_link` **~190x plus rapide**
  (22,8 µs → 119 ns) sur une vérification d'atteignabilité profonde.
- Le coût du build checked est **extrêmement dépendant de l'ordre des liens** :
  ~0,9 ms en forward (le sous-graphe aval de la destination n'existe pas
  encore, le BFS de validation est trivial) contre **82 ms en ordre inverse**
  (~92x). La feature `unchecked` efface la différence (806 vs 854 µs) — son
  « ~100x plus rapide » ne se matérialise que pour les ordres à validation
  profonde.
- `try_rebuild_closure()` sur un DAG dense n=1000 (p=0.03, ~15k arêtes) coûte
  **~176 ms** (O(V·(V+E))) — un futur `GraphBuilder` faisant un seul rebuild
  à `build()` doit le budgéter.
- Décision (phase 0) : `Graph::default()` **garde `closure_valid = false`**
  (closure dormante) ; le chemin incrémental reste opt-in via un appel
  explicite à `try_rebuild_closure()` (P0 MR 2 : inclut désormais la passe
  `validate_global` fail-closed — voir la note A/B ci-dessous).

### Note A/B — P0 MR 2 (2026-12-27, `agent/fix-p0-closure-integrity`)

A/B ciblé sur master `d59effa` vs la branche MR 2 (Criterion, même répertoire
target, `--sample-size 10 --warm-up-time 1 --measurement-time 2`, machine
partagée — **petits échantillons, bruit dominant pour les benches à l'échelle
µs**) :

| Bench | master | MR 2 | delta |
|---|---|---|---|
| `closure: rebuild_closure` → `try_rebuild_closure` (DAG n=1000) | 176,0 ms | 188,1 ms | **+6,9 %** (attendu : la passe `validate_global` fail-closed est désormais incluse) |
| `closure: build link-by-link` (n=1000) | 890,6 µs | 965,8 µs | +9,5 % (échelle du bruit, voir ci-dessous) |
| `closure: build link-by-link, ordre inverse` | 82,3 ms | 83,9 ms | +1,9 % (échelle du bruit) |
| `closure: validate_new_link`, dormante / fraîche | 21,7 µs / 115,6 ns | 22,6 µs / 118,6 ns | +5,0 % / +2,7 % (échelle du bruit) |
| `closure: is_ancestor`, dormante / fraîche | 21,6 µs / 22,5 µs | 22,6 µs / 22,7 µs | +3,4 % / +0,7 % (fraîche : p=0,51, non significatif) |
| `meld (n=100 + n=100)` | 18,5 ms | 17,9 ms | −4,0 % (bruit : MR 2 ne touche pas le chemin meld) |

Lecture : la **seule régression structurelle attendue est la reconstruction de
la closure** (+~7 %), qui budgète désormais la passe `validate_global`
fail-closed — le prix de ne jamais marquer fraîche un graphe incohérent.
L'invalidation `add_node`/`get_mut` elle-même est un simple store de bool par
appel (coût non mesurable quand la closure est déjà dormante) ; son vrai coût
est *voulu* : après invalidation d'une closure fraîche, les opérations
suivantes basculent sur le BFS à la volée jusqu'au prochain
`try_rebuild_closure()` explicite. Tous les autres deltas (≤ ~10 % sur benches
à l'échelle µs, et l'« amélioration » meld) sont dans le bruit de machine
partagée à cette taille d'échantillon — re-mesurer sur un runner dédié avant
toute conclusion de performance.

### Note A/B — `update_payload` atomique A3-3 (2026-12-31, `agent/fix-update-payload-atomic`)

Comparaison **intra-run** de l’implémentation atomique et validée globalement,
basée sur `14d8075` (valeurs Criterion par défaut : 3 s de warm-up, 5 s de
mesure, 100 échantillons ; `cargo bench --bench bench -- payload_update`).
Deux graphes n=600 identiques sont construits depuis la même seed avec closure
reconstruite à neuf dans chaque cas. Chaque itération édite le payload d’un
nœud (ids rotatifs) puis appelle `validate_new_link` sur une paire valide fixe :

| Bench (intra-run) | temps (moyenne) |
|---|---|
| édition `get_mut` + `validate_new_link` (closure **invalidée** → chemin dormant BFS) | **192,79 µs** [192,32 – 193,32] |
| édition `update_payload` + `validate_new_link` (closure **préservée** → lookups O(1)) | **21,458 µs** [21,430 – 21,490] |

Lecture : sur le chemin rapide `Multitree` intégré avec closure fraîche,
la mutation atomique par candidat rend le workflow édition + validation
**~9,0× plus rapide (−88,9 %)**. Les deux bras ont tourné immédiatement l’un
après l’autre dans la même session ; des outliers étaient présents des deux
côtés (machine partagée), mais le ratio est très au-dessus du bruit. Cette
mesure remplace la note pré-atomique du 2026-12-30. Elle ne représente **pas**
les closures périmées ni les contraintes externes : ceux-ci conservent par
défaut la validation complète `validate_global`.

## Baseline GraphBuilder (phase 2, 2026-12-21)

Benchmarks du `GraphBuilder` déclaratif (branche `feat/graph-builder`) :
les mêmes données source (DAG aléatoire n=1000 p=0.03, ~15k arêtes, extraites
une fois) passant par chaque chemin de construction. Benches :
`cargo bench --bench bench -- builder` (préfixe `builder:` dans
`benches/bench.rs`), features par défaut vs `--features unchecked`. Même
machine bruitée que ci-dessus — seuls les grands ratios sont significatifs.

| Benchmark (n=1000) | défaut (checked) | `--features unchecked` |
|---|---|---|
| lien par lien, ordre forward | 5,6 ms | 4,1 ms |
| lien par lien, **ordre inverse** | **856 ms** | 4,1 ms |
| `GraphBuilder::build` (closure différée) | 14,9 ms | 14,3 ms |
| `GraphBuilder::build_with_closure` | 194 ms | 200 ms |
| `GraphBuilder::build`, multitree | 4,8 ms | ignoré* |
| `GraphBuilder::build`, chaîne | 1,8 ms | 1,9 ms |
| `GraphBuilder::build`, étoile | 1,9 ms | 1,9 ms |
| `GraphBuilder::build`, pondéré | 15,0 ms | 14,5 ms |
| `validate_new_link` après build différé | 22,8 µs | 22,8 µs |
| `validate_new_link` après build eager | **119 ns** | 115 ns |

\* Sous `unchecked`, le générateur `random_multitree` saute lui-même la
validation des liens et émet des diamants — le builder les rejette à juste
titre (fail-closed observé pendant le benchmarking), donc ce bench est gaté
sur `not(unchecked)`.

Constats :

- **Le builder est indépendant de l'ordre** (~14-15 ms sur le DAG dense)
  alors que le lien-par-lien checked varie de 5,6 ms (forward) à **856 ms**
  (inverse, ~153x — la sensibilité à l'ordre de la phase 0). Sur les ordres à
  validation coûteuse le builder gagne d'un facteur **~57x** ; sur les ordres
  forward (validation par lien triviale) le lien-par-lien reste ~2,7x plus
  rapide. Ce coût est assumé et documenté ; le lien-par-lien reste le chemin
  par défaut.
- `build_with_closure` ≈ builder + un `try_rebuild_closure()` (~176 ms, baseline
  phase 0) — le prix opt-in des checks de lien O(1).
- `validate_new_link` sur un graphe à closure eager est **~190x plus rapide**
  que sur un graphe différé (22,8 µs → 119 ns), cohérent avec la phase 0 :
  le seul consommateur de la closure est la validation de lien.
- Bénéfices fonctionnels indépendants de la vitesse brute : fail-closed
  (aucun graphe invalide n'est jamais retourné), références avant déclaration,
  refus immédiat des ids dupliqués, erreurs structurées portant l'index de
  l'opération fautive.

## Baseline transactions (phase 3, 2026-12-21)

Surcoût du MVP clone-on-write (`Graph::transaction`), chaîne n=1000, 100
liens skip validés. Benches : `cargo bench --bench bench -- transaction`
(préfixe `transaction:` dans `benches/bench.rs`). Même machine bruitée — les
petits deltas sont indicatifs seulement.

| Benchmark (chaîne n=1000) | temps |
|---|---|
| direct 100 liens (graphe préexistant) | 9,4 ms |
| transaction : 100 liens + commit | 9,6 ms (+~2 %) |
| transaction : commit seul (coût pur du clone) | 257 µs |

Constats :

- Le coût du clone MVP est ~257 µs à n=1000 ; sur 100 liens validés la
  transaction ajoute ~2 % par rapport à l'exécution directe — coût assumé et
  documenté. Le journal in-place optimisé reste **reporté** (phase 3 du plan)
  tant que les mesures ne justifient pas sa complexité.
- `meld` migré vers la transaction : comportement préservé (suite existante
  verte) ; pas de delta perf fiable sur cette machine bruitée (les runs
  varient de 0,5 à 1,9 ms avant comme après la migration).
- `duplicate_subtree` migré : un échec en cours d'écriture (lien de greffe
  rejeté par `DateRooted` sur une copie au nom daté) laisse désormais le
  graphe strictement inchangé — test de régression ajouté (il aurait échoué
  avant la migration).
- `try_compact_ids()` ajouté : variante stricte refusant les entrées
  incohérentes (références dangling, poids à endpoints inconnus) au lieu de
  les dropper silencieusement ; `compact_ids` inchangé pour compatibilité.

## Validation de la vue non orientée (MR 3, 2026-12-26)

Coût de `Graph::try_undirected()` sur des `Dag` compacts construits avec
`GraphBuilder` : chaîne plus liens forward skip-10, poids `u64`. Commande :
`cargo bench --bench undirected --features petgraph-compat -- --quick`
(mode quick de Criterion, même machine bruitée — valeurs indicatives, pas un
gate de performance).

| Nœuds | Arêtes orientées | Temps de validation (médiane) |
|---:|---:|---:|
| 100 | 189 | ~94 µs |
| 1 000 | 1 989 | ~1,24 ms |
| 5 000 | 9 989 | ~6,91 ms |

L'implémentation trie ids/arêtes pour des témoins déterministes et contrôle la
cohérence puis les paires non orientées normalisées : temps expected
**O(V log V + E log E)** et mémoire temporaire O(V + E). La compacité est
vérifiée avant toute allocation indexée par nœud : un grand id invalide ne
provoque donc jamais une allocation O(max_id). Source du benchmark :
`benches/undirected.rs`.

## Round post-MR 1–4 (2026-12-26) — impact mesuré des ajouts de session

Round mesurant l'impact des quatre MR de fiabilisation `petgraph-compat`
fusionnées le 2026-12-26 (PR #62–#65, Unreleased) sur master `32fdb31`.
Harnais de session reconstruit avec le même générateur xorshift64 seed=42
que `examples/crosslib/` — graphe **bit-identique** partout : n=1000,
p=0.003 → **1483 arêtes**, poids [0,100) ; générateur Python répliqué à
l'identique (1483 arêtes vérifiées des deux côtés). Protocole : build +
30 reps (toposort + dijkstra depuis 0), hyperfine `-N -w 3 -r 15/30`,
binaires release, exports JSON filtrés avec jq. Oracles cohérents entre
libs (toposort 1000 nœuds, dijkstra 22 atteignables — rustworkx 21 =
source exclue, convention d'API). Machine partagée bruitée ; rustworkx
0.18.1 / networkx 3.7 (mêmes versions que les rounds précédents).

⚠️ Caveats : protocole différent des rounds v0.10/v0.15 (pas d'export
dans le workload) → comparer les **coûts absolus** entre rounds, pas
seulement les ratios ; les chiffres Python incluent le démarrage de
l'interpréteur ; l'A/B pré/post-MR1 est la seule comparaison stricte à
protocole identique. Détail complet et exports bruts :
[wiki — Benchmarks](https://github.com/Ciriol/mirt/wiki/Benchmarks)
(section post-MR 1–4).

### A/B isolant les ajouts (30 runs, même binaire)

| chemin | pré-MR1 (`4c308fd`) | actuel (`32fdb31`) | écart |
|---|---|---|---|
| petgraph-compat (toposort + dijkstra sur `&Graph`) | 15,29 ms ± 0,77 | 16,75 ms ± 0,95 | **+9,5 %** |
| natif mirt (`topological_order` + dijkstra) | 11,99 ms ± 0,39 | 12,13 ms ± 0,58 | +1,2 % (bruit) |

**MR 1 (tri canonique des itérateurs) : +~9-10 % sur le seul chemin
petgraph-compat** (reproductible : +8,1 % puis +9,5 %) — prix assumé du
déterminisme. Chemin natif inchangé. MR 2 (CI) : aucun impact runtime.

### Opposition cross-librairies (15 runs, wall build + 30 reps)

| bibliothèque | wall | vs petgraph | RSS pic |
|---|---|---|---|
| petgraph 0.8.3 | **3,59 ms** ± 0,20 | 1x | 3,5 MiB |
| daggy 0.9 | 3,51 ms ± 0,07 | 0,98x | 3,6 MiB |
| **mirt natif** | **12,59 ms** ± 1,57 | **3,5x** | 3,6 MiB |
| **mirt petgraph-compat** | **16,76 ms** ± 1,20 | **4,7x** | 3,6 MiB |
| rustworkx 0.18.1 | 450,2 ms ± 5,3 | 125x* | 14,6 MiB |
| networkx 3.7 | 699,6 ms ± 14,6 | 195x* | 33,8 MiB |

\* inclut le démarrage Python. **Mémoire quasi identique à petgraph**
(3,6 vs 3,5 MiB) ; mirt reste ~35x devant rustworkx et ~55x devant
networkx (leurs walls proches du round v0.15.0 : 445/750 ms). **Pas de
régression nouvelle** hors le +9 % compat ci-dessus : les écarts restent
les trade-offs documentés (build validé, requêtes HashMap).

### Coûts opt-in des MR 3 et 4

- Criterion `benches/undirected.rs --quick` (même protocole que le round
  MR 3 ci-dessus) : validation `try_undirected` n=100 **93,8 µs**
  (93,7 µs), n=1000 **1,14 ms** (1,24 ms), n=5000 **6,60 ms** (6,91 ms) →
  **stable**.
- Helper MR 4 `try_undirected_compacted` (graphe 900 nœuds à trous après
  100 `remove_node`) : **~2,4 ms/appel** (clone + `try_compact_ids`
  strict + double validation) — opt-in uniquement, zéro si non appelé.

**Verdict** : seul impact mesurable = +~9-10 % sur les algorithmes
petgraph via `&Graph` (MR 1, prix du déterminisme ; le tri paresseux est
une piste de suite, pas urgente). Tout le reste est opt-in ou sans impact.
