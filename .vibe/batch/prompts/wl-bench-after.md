# Tâche {{TASK_ID}} — perfs APRÈS le passage au WL bidirectionnel (comparaison à la baseline)

Tu travailles en **readonly** dans un worktree détaché du dépôt mirt-core
({{REPO_ROOT}}) : **ne modifie aucun fichier suivi par Git** (tu peux exécuter des
commandes, y compris `cargo bench` qui écrit dans target/ ignoré par Git). Aucun
secret, pas de réseau, ne touche pas au vault clin.

Contexte : master inclut maintenant (1) le passage au WL bidirectionnel —
`canonical_hash` itéré bidirectionnel plafonné à n rounds, `canonical_hash_fast`
bidirectionnel à 2 rounds, `dfs_sequence_hash` et `bottom_up_labels` INCHANGÉS —
et (2) la série de benchs avec `benches/baseline-series.md`, qui contient les
médianes AVANT le changement (code enfants-seulement).

## Mission

1. Lis `{{REPO_ROOT}}/{{BASELINE_FILE}}` (baseline AVANT) et `benches/bench.rs`
   pour retrouver les noms exacts des benchs hash et la commande utilisée.
2. Exécute les mêmes benchs hash sur le code ACTUEL, avec les mêmes flags
   Criterion que la baseline (ex.
   `cargo bench --bench bench -- --warm-up-time 1 --measurement-time 3 --sample-size 10`,
   en filtrant par substring si nécessaire pour tenir dans le time_limit) :
   `canonical_hash`, `canonical_hash_fast`, `dfs_sequence_hash` à chaque taille
   n ∈ {100, 500, 1000, 2000} × p ∈ {0.02, 0.1} présente dans la baseline.
3. Compare médiane par médiane avec la baseline.

## Livrable (réponse finale, en français)

- Tableau avant/après par bench hash : médiane AVANT, médiane APRÈS, variation %.
- `dfs_sequence_hash` sert de témoin (code inchangé) : sa variation doit être dans
  le bruit de mesure (±10 %) — si elle dérive fortement, signale-le (bruit de
  machine possible).
- Conclusion chiffrée : surcoût du WL bidirectionnel sur `canonical_hash` et
  `canonical_hash_fast`. Ordre de grandeur attendu : ×2–3 sur le fast (2 rounds +
  voisins parents), jusqu'à ×2-3 sur le full selon la profondeur. **Signale
  explicitement toute régression > ×4** ou toute régression sur le témoin.
- Commandes exécutées + verdicts. Ne rien modifier d'autre.
