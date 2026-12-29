# Tâche {{TASK_ID}} — baseline perf des benches `validate_new_link` (AVANT modification C5)

Tu travailles dans un worktree Git dédié (branche `agent/batch-{{TASK_ID}}`)
du dépôt mirt-core (bibliothèque Rust de multitarbres/DAG, MSRV 1.89, SemVer
strict, workflow MR uniquement). Mission strictement locale : ne push rien,
ne commit rien (l'orchestrateur commit pour revue humaine), n'accède à aucun
secret, n'envoie rien sur le réseau, et **ne touche pas au vault clin**
(~/Documents/Vaults-clin).

## Contexte

Un arbitrage mainteneur (2026-12-29, note vault 125) ajoute une garde
`origin == dest -> Err(LinkError::SelfLoop)` en tête de
`Multitree::check_link` et `Dag::check_link` (src/constraints.rs) —
defense-in-depth C5 : les gardes API (`validate_new_link` src/model.rs:2490,
`link_weighted` :2532) rejettent déjà le self-loop AVANT d'appeler
`C::check_link`, mais le trait seul ne le détectait pas (`reaches(a,a)` =
faux). La garde coûte O(1) par appel ; ce lot mesure la baseline AVANT pour
prouver l'absence de régression après.

## Mission

1. Vérifie que le worktree est propre (`git status --porcelain` ne doit rien
   montrer) et note le HEAD (`git rev-parse HEAD`).
2. Localise les benches Criterion existants dans `benches/bench.rs` :
   `validate_new_link (n=600, p=0.05)` et les deux benches
   `closure: validate_new_link, dormant closure (n=1000 DAG)` /
   `closure: validate_new_link, fresh closure (n=1000 DAG)`.
3. Exécute EXACTEMENT ce protocole (il sera rejoué à l'identique après
   modification — ne change aucun flag) :

   ```bash
   cargo bench --bench bench -- --warm-up-time 2 --measurement-time 5 --sample-size 20 'validate_new_link' 2>&1 | tee /tmp/c5-avant-bench.txt
   ```

   Le filtre `validate_new_link` matche les 3 benches ci-dessus. Relève pour
   CHAQUE bench la ligne `time: [low mean high]` de Criterion (typiquement
   « time: [4.4012 us 4.4523 us 4.5067 us] »).
4. Si une commande échoue, itère (problème de compilation des benches :
   signale-le dans ta réponse SANS modifier src/ ni benches/).

## Réponse finale (français) = rapport de baseline

- HEAD mesuré, propreté du worktree ;
- pour chacun des 3 benches : `time: [low mean high]` exact tel qu'imprimé
  par Criterion, et le mean en µs ;
- le chemin du fichier brut /tmp/c5-avant-bench.txt ;
- tes constats éventuels (bruit machine, benches absents, etc.).

## Contraintes strictes

- Ne crée/modifie AUCUN fichier du dépôt (mesure seule ; exports dans /tmp
  autorisés). Ne touche ni à src/, ni tests/, ni benches/, ni Cargo.toml,
  ni .vibe/.
- N'ajoute aucune dépendance.
