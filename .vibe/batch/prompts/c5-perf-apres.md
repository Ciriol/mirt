# Tâche {{TASK_ID}} — mesure perf APRES + vérification de la garde C5 check_link

Tu travailles dans un worktree Git DÉTACHÉ en LECTURE SEULE du dépôt
mirt-core. Il contient la modification C5 (garde `origin == dest ->
Err(LinkError::SelfLoop)` en tête de `Multitree::check_link` et
`Dag::check_link`, rustdoc alignée, nouveau fichier de tests
`tests/c5_check_link_selfloop.rs`), committée par l'orchestrateur. Mission
STRICTEMENT locale et read-only sur le dépôt : ne crée ni ne modifie aucun
fichier du dépôt, ne commit rien, aucun secret, pas de réseau, et **ne
touche pas au vault clin** (~/Documents/Vaults-clin). Le build cargo est
autorisé (target/ est gitignoré) ; exports dans /tmp autorisés.

## Mission

1. **État** : `git status --porcelain` (doit être vide), `git rev-parse
   HEAD`, `git log --oneline -3`.
2. **Périmètre du diff** : `git diff --stat {{BASE_REF}}` et
   `git diff {{BASE_REF}} -- src/constraints.rs` — vérifier que le diff ne
   touche QUE src/constraints.rs (garde + rustdoc) et le nouveau fichier
   tests/c5_check_link_selfloop.rs ; aucun Cargo.toml / CHANGELOG / .vibe /
   autre module. Vérifier que la garde est bien en PREMIÈRE instruction des
   DEUX impls (Multitree ET Dag) et que DateRooted n'a pas été modifié
   structurellement.
3. **Mesure APRES** — rejouer EXACTEMENT le protocole de la baseline :

   ```bash
   cargo bench --bench bench -- --warm-up-time 2 --measurement-time 5 --sample-size 20 'validate_new_link' 2>&1 | tee /tmp/c5-apres-bench.txt
   ```

   puis lire le rapport de baseline AVANT dans {{BASELINE_FILE}} et comparer
   pour chacun des **5 benches** matchés par le filtre `'validate_new_link'`
   (`validate_new_link (n=600, p=0.05)`,
   `closure: validate_new_link, dormant closure (n=1000 DAG)`,
   `closure: validate_new_link, fresh closure (n=1000 DAG)`,
   `builder: validate_new_link after deferred build (n=1000 DAG)`,
   `builder: validate_new_link after eager build (n=1000 DAG)`) : mean avant /
   mean après, ratio. Rappel : machine bruitée — un |Δ| < 10 % est du bruit
   (notes vault 66/80) ; la garde étant O(1), on attend un delta dans le
   bruit.
4. **Exécution** : `cargo test --test c5_check_link_selfloop` (5/5 verts) et
   `cargo test` (config défaut) — relève les compteurs, 0 échec.
5. **Contrats** : en relisant le diff et le code — (a) les 3 sites d'appel
   de `check_link` (src/model.rs:2511, :2556, src/constraints.rs:278) sont
  -ils tous précédés de la garde API SelfLoop ou héritent-ils de la garde
   trait (délégation DateRooted) ? Conclure : zéro changement de
   comportement de l'API publique. (b) La rustdoc (trait + 2 impls + struct
   Multitree + DateRooted) est-elle alignée avec le nouveau comportement ?
6. **Anti-dérive** : argumenter — la suppression de la garde dans l'une des
   deux impls ferait-elle échouer les tests 1-3 de
   tests/c5_check_link_selfloop.rs ? Oui/non argumenté.

## Réponse finale (français) = rapport APRES + verdict

- HEAD, propreté, périmètre du diff (conforme / écarts) ;
- tableau avant/après par bench (mean, ratio) + conclusion bruit/régression ;
- compteurs de tests ;
- réponses (a)/(b) contrats, anti-dérive argumentée ;
- **verdict final : CONFORME ou NON CONFORME** (argumenté).
