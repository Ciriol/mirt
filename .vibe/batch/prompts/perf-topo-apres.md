# Tâche {{TASK_ID}} — mesure perf de `topological_order` (APRÈS modification)

Tu travailles dans un worktree Git DÉTACHÉ en LECTURE SEULE du dépôt mirt-core.
Il contient : (a) `examples/bench_topological_order.rs` (bench de référence) et
(b) la modification de `Graph::topological_order` (BinaryHeap, tie-break
ascendant). Mission STRICTEMENT locale et read-only sur le dépôt : ne crée ni
ne modifie aucun fichier du dépôt, ne commit rien, aucun secret, pas de
réseau, et **ne touche pas au vault clin** (~/Documents/Vaults-clin) —
l'orchestrateur consolide les notes vault lui-même. Tu peux écrire des exports dans /tmp. Le build cargo est autorisé
(target/ est gitignoré).

## Mission

1. Vérifie que le worktree est propre (`git status --porcelain` ne doit rien
   montrer) et note le HEAD (`git rev-parse HEAD`).
2. `cargo build --release --example bench_topological_order`.
3. Re-exécute le protocole de mesure IDENTIQUE à la baseline :
   - pour chaque shape `antichain`, `chain`, `random` et chaque n dans
     `500 1000 2000 4000` : 3 exécutions de
     `./target/release/examples/bench_topological_order <shape> <n> 5` ;
     relève `per_call`, `first5`, `acc`, `valid` ;
   - hyperfine (`/usr/bin/hyperfine`) :
     `hyperfine -w 2 -r 3 --export-json /tmp/topo-apres-antichain.json './target/release/examples/bench_topological_order antichain 2000 20'`
     et idem `chain 50000 5` (export `/tmp/topo-apres-chain.json`).
4. Lis le rapport de baseline AVANT dans {{BASELINE_FILE}} et compare :
   tableau avant/après par shape × n avec ratios (avant / après).
5. Vérifications de correction :
   - `cargo test --release topological` (les tests liés à l'ordre
     topologique doivent passer) ;
   - sur `antichain` : `first5` doit être ASCENDANT `[0, 1, 2, 3, 4]`
     (avant : descendant `[n-1, n-2, …]`) et `acc` doit avoir changé
     (checksum sensible à l'ordre) ;
   - sur `chain` : `first5` reste `[0, 1, 2, 3, 4]` et `acc` doit être
     IDENTIQUE à la baseline (l'ordre d'une chaîne est unique →
     non-régression forte) ;
   - `valid=true` sur toutes les shapes et tous les n.

## Réponse finale (français) = rapport de mesure APRES

- HEAD mesuré, propreté du worktree ;
- tableau avant/après par shape × n (per_call médian) + ratios ;
- résultats hyperfine avant/après ;
- conformité des attendus first5/acc/valid (y compris acc identique sur
  chain) ;
- résultat de `cargo test --release topological` ;
- verdict : gain perf quantifié, non-régression d'ordre, anomalies
  éventuelles.
