# Kit batch multi-agents — mirt-core

Workflows **batch parallélisés** sur l'**API Mistral (La Plateforme)**, pour ne pas
consommer le quota de l'abonnement CLI Vibe réservé à l'interactif. Revue de code,
génération de tests, documentation, refactoring : chaque tâche est un run headless
`vibe -p` isolé, borné en coût/temps/tours, dans un **worktree dédié**. Tout garde
non `ok` fait échouer le lot et **rien ne merge sans revue humaine (MR)**.

Pour réinstaller ce workflow personnel sur une nouvelle machine, suivre le
[guide de rejeu](../../docs/rejouer-batch.md), qui enchaîne prérequis, `doctor`
hors ligne, dry-run et smoke réel payant.

## Principe

- Sessions **interactives** (ce CLI) → abonnement CLI (auth OIDC), inchangé.
- Runs **batch** → `MISTRAL_API_KEY` exportée + `vibe -p` → crédits **API La Plateforme**.
- Parallélisme = processus `vibe -p` indépendants lancés via `xargs -P` (`1..32`).
- Chaque run est borné par `--max-price`, `--max-turns`, `--time-limit`, un watchdog
  externe et un **budget cumulé atomique** pour tout le lot.
- Le mode `--dry-run` est validé avant les prérequis réels : il ne demande ni clé,
  ni réseau, ni `vibe`, ni `flock`, ni betterleaks, et utilise une racine temporaire
  jetable qui ne peut pas écraser les jobs d'un lot réel.
- `doctor.sh` vérifie les prérequis locaux et le manifeste **sans appel API** et
  **sans lire le contenu de la clé** ; il ne teste ni sa validité distante ni les
  modèles réellement servis.

## Fichiers

```
.vibe/
├── config.toml              # modèles et prix (rend les plafonds opérationnels)
├── agents/
│   ├── reviewer.toml        # revue read-only        → mistral-large-4-0
│   ├── testgen.toml         # génération de tests     → mistral-5-0-flash
│   ├── docs.toml            # documentation           → mistral-5-0-nano
│   └── refactor.toml        # refactoring borné       → mistral-large-4-0
└── batch/
    ├── run-batch.sh         # orchestrateur fail-closed
    ├── run-one.sh           # run isolé, gardes et métriques
    ├── common.sh            # clé, préflight, budget, validation, redaction
    ├── doctor.sh            # prérequis locaux, sans API ni lecture du secret
    ├── tasks.toml           # manifeste (lot 1 : 20 tâches read-only)
    ├── prompts/             # gabarits ({{VARIABLE}})
    ├── tests/test-kit.sh    # tests E2E avec shims, sans API
    └── README.md            # ce fichier
```

Les profils épinglent leur modèle par défaut (`active_model`) ; le manifeste peut le
surcharger (`model = ...`). Pour qu'ils existent dans les worktrees détachés,
`.vibe/config.toml` et `.vibe/agents/` doivent être **commités et propres** avant un
run réel ; l'orchestrateur refuse sinon de démarrer.

## Prérequis

1. **Outils Linux** : `bash >= 5.2`, `jq`, `git`, `yq` (Go), `curl`, `python3`, `flock`,
   `timeout`, `stat`/`realpath` GNU, `betterleaks` et `testwash` 0.21.0 (binaire autonome,
   install `scripts/install.sh` à SHA256SUMS vérifié — requis en mode **write** pour le
   guard TESTWASH, voir ci-dessous). Un run réel exige aussi `vibe` avec les
   flags headless testés avec Vibe 3.2.9. `prek` sert aux hooks locaux/CI.
2. **Clé API** : créer une clé dans console.mistral.ai, puis :
   ```bash
   mkdir -p ~/.secrets && chmod 700 ~/.secrets
   printf 'MISTRAL_API_KEY=<ta-clé>\n' > ~/.secrets/mistral-api.env
   chmod 600 ~/.secrets/mistral-api.env
   ```
   Le fichier doit appartenir à l'utilisateur courant et être en mode `600` ou `400`.
   **Ne pas la mettre dans `~/.vibe/.env`**, sous peine de basculer aussi l'interactif
   sur la facturation API. Le fichier n'est jamais `source` : formats acceptés =
   `MISTRAL_API_KEY=<clé>`, `export MISTRAL_API_KEY=<clé>`, espaces autour de `=`,
   guillemets simples/doubles, CRLF, ou token nu. Alternative : exporter
   `MISTRAL_API_KEY` dans le shell. Un fichier chiffré **sops+age** est également
   pris en charge via `MISTRAL_API_ENV_FILE` et `SOPS_AGE_KEY_FILE`.
3. **Préflight authentifié du run réel** : avant tout run payant, `GET /v1/models`
   doit répondre HTTP 200 et exposer tous les modèles sélectionnés. L'en-tête
   Authorization est passé à `curl -K -` par **stdin**, jamais dans argv ni dans
   un fichier. Une erreur 401, un modèle absent ou une réponse invalide bloque le
   lot avant tout appel Vibe. Le `doctor.sh` hors ligne ne remplace pas ce contrôle :
   il ne contacte pas l'API et ne valide pas la clé distante.
4. **Prix** : ceux de `.vibe/config.toml` sont indicatifs (2026-12-28), à confirmer
   dans la console. Tout modèle sans prix d'entrée **et** de sortie est refusé.

## Utilisation

```bash
# Diagnostic local : aucun appel API, contenu de la clé non lu
.vibe/batch/doctor.sh

# Prévisualiser sans clé, réseau ni run
.vibe/batch/run-batch.sh --dry-run --no-fetch

# Lancer tout le lot 1 (20 revues read-only, 4 parallèles)
.vibe/batch/run-batch.sh

# Sous-ensemble / réglages
.vibe/batch/run-batch.sh --no-fetch --only review-date,audit-ci --parallel 2
.vibe/batch/run-batch.sh --no-fetch --parallel 8 --max-budget 20
```

`BATCH_ROOT` et `REPO_ROOT` doivent être **disjoints dans les deux sens** (canonicalisation
`realpath -m`) : le kit refuse une racine dans le dépôt ou un ancêtre du dépôt, avant
toute création. Un `flock` non bloquant sur `$BATCH_ROOT/.lock` est pris **avant la moindre
écriture de manifeste/job** et interdit deux orchestrateurs sur la même racine. Ne pas lancer
de lots concurrents sur le même `REPO_ROOT`, même avec des racines différentes :
les verrous internes de `git worktree` restent partagés et un échec serait fail-closed.
Ne pas modifier le dépôt pendant un run : la baseline `HEAD` + `git status` du dépôt
principal est comparée à l'arrivée de **chaque tâche, readonly et write**.

Résultats dans `~/.cache/mirt-batch/` (surchargeable via `BATCH_ROOT`) :

```
runs/<id>/
├── prompt.md          # prompt rendu
├── answer.md          # LIVRABLE : rapport/réponse finale
├── export.json        # métriques minimales : usage, coût, stop reason, outcome
├── stderr.log         # diagnostics Vibe
├── summary.json       # rc, durée, coût, tokens, guard, workdir, base SHA
├── git-status-after.txt
├── session/           # seulement si KEEP_VIBE_SESSION=1 (brut sensible)
└── WARNING-*.txt      # seulement si une garde Git/clé se déclenche
worktrees/<id>/        # worktree dédié ; readonly propre supprimé à la fin
cost-ledger.jsonl      # réservations puis coût réel ou plafond conservateur
preflight-*.json       # preuve du préflight authentifié
last-summary.md        # tableau agrégé + budget + résultat du scan
../<racine>-betterleaks.log  # journal du scan, hors de la racine scannée
```

## Isolation et gardes fail-closed

- **Readonly** : worktree détaché sur le SHA exact de `HEAD`, profil sans `write_file`
  ni `edit`. Le worktree propre est supprimé à la sortie ; un worktree modifié est
  conservé pour forensics. Toute différence Git donne `GIT-DIRTY` et fait échouer le lot.
- **Write** : worktree sur une branche `agent/batch-<id>`, créée depuis le SHA exact du
  **HEAD courant**. La config validée est donc identique, y compris sur une branche agent
  déjà commitée et avancée par rapport à `origin/master` ; pull/rebase explicitement avant
  le run si une autre base est voulue. Worktree, branche et diff sont conservés ; aucun
  commit/push/PR/merge automatique. Le checkout principal est surveillé en write comme en
  readonly : ses modifications donnent aussi `GIT-DIRTY`.
- **Budget** : plafond cumulé par défaut = somme des `max_price` sélectionnés,
  surchargeable par `--max-budget` ou `BATCH_BUDGET`. Réservation après validations et
  juste avant l'appel, settlement atomique au coût réel. Si le coût est illisible,
  le plafond de la tâche est comptabilisé par prudence au lieu de libérer la réserve.
  `BUDGET-EXCEEDED`, `BUDGET-ERROR`, `COST-UNKNOWN` et `COST-OVER` font échouer le lot.
- **Temps** : `timeout -k "$WATCHDOG_GRACE" "$((TIME_LIMIT + WATCHDOG_GRACE))"`
  (grace 60 s par défaut). `ARTIFACT-ERROR` signale un échec de réduction des exports.
- **Artefacts Vibe** : `--output-dir` copierait la config effective complète et le
  journal. La recherche exacte de clé et le scan betterleaks ont d'abord lieu sur ces
  **bruts**. Ensuite, par défaut, `export.json` est réduit aux métriques/opérations
  utiles et `session/` est supprimé. `KEEP_VIBE_SESSION=1` conserve explicitement ces
  bruts potentiellement sensibles. Après une alerte betterleaks ou `KEY-LEAK`, la
  minimisation est **différée** pour préserver les preuves incriminées.
- **Clé API** : recherche des octets exacts de `MISTRAL_API_KEY` dans tous les artefacts,
  **binaires inclus**. `KEY-LEAK` domine tout, remplace la clé par `***REDACTED***` sans
  suivre les symlinks et fait échouer le lot. **Révoquer/régénérer la clé après une alerte.**
- **Scan indépendant** : betterleaks parcourt toute la racine du lot **avant toute
  minimisation**, y compris preflight, exports/journaux Vibe et worktrees. Le scan brut utilise
  `--confidence=medium --max-decode-depth=0 --redact --exit-code=1` : les faux
  positifs `LOW` des métadonnées Vibe et l'expansion récursive des exports ne
  bloquent plus les runs. Toute détection retenue reste **bloquante**. Limite :
  les secrets génériques uniquement `LOW` ou uniquement visibles après décodage ne
  sont pas bloqués par ce scan ; la recherche exacte de la clé API reste sans filtre.
- **Guard TESTWASH (mode `write` uniquement)** : après le run, le diff complet du
  worktree vs la base (`git add -A` puis `git diff --cached <base>`, fichiers non
  trackés inclus) est piped dans `testwash --fail-on error`
  (https://github.com/Echolonius/testwash, v0.21.0, MIT, zero-LLM). Toute détection
  (test supprimé/skippé, assertion affaiblie, tolérance relâchée, tampering CI ou
  de policy) fait passer le guard à `TESTWASH` et **fait échouer le lot** ; le rapport
  est conservé dans `runs/<id>/testwash.log` + `WARNING-testwash.txt`. Binaire
  absent en mode write → `TESTWASH-MISSING`, aussi bloquant. En `readonly` le guard
  n'est pas exécuté. Le même binaire est utilisé par le hook prek
  `testwash-staged` (`.pre-commit-config.yaml`) et le job CI `testwash`
  (`.github/workflows/tooling.yml`, action épinglée SHA + `verify-provenance: true`),
  avec la config racine `testwash.toml`.

Tout `rc` de tâche non nul, summary absent, guard non `ok`, dépassement du budget
ou échec betterleaks donne un code de sortie global non nul.

## Ajouter des tâches

```toml
[[tasks]]
id = "testgen-date"
agent = "testgen"
model = "mistral-5-0-flash"        # optionnel si identique au défaut
prompt = "prompts/mon-gabarit.md"  # relatif à .vibe/batch/, sans traversal
mode = "write"                     # readonly (défaut) ou write
max_price = 3.0
vars = { TARGET = "src/date.rs", FOCUS = "trous de couverture Result" }
```

Les ids suivent `^[a-z0-9][a-z0-9-]{0,63}$` et doivent être uniques. Le manifeste
valide aussi le mode, les outils de l'agent, les entiers positifs, les limites
numériques, les gabarits et la tarification avant de créer le moindre chemin dérivé.
Variables de gabarit : `{{TASK_ID}}`, `{{REPO_ROOT}}` + celles de `vars`.

Lots suggérés : tests de couverture/property-based, puis refactoring borné. En mode
`write`, les profils et la config doivent déjà être commités pour être présents dans
le worktree ; les modifications produites restent à relire dans une MR.

## Manifeste dédié — issue #82

`tasks.issue-82.toml` regroupe les 6 tâches du plan de résolution de l'issue #82
(« clarity, readability, perhaps be less ambitious ») : triage readonly, 4 lots
`write` (PayloadNode, structure README, rustdoc complexité/`try_undirected`,
parité EN de `docs/` + Binder) et revue croisée readonly. Il se lance avec
`--manifest` (lot 1 dans `tasks.toml` reste inchangé) :

```bash
# prévisualiser (hors ligne, sans clé)
.vibe/batch/run-batch.sh --manifest .vibe/batch/tasks.issue-82.toml --dry-run --no-fetch
# exécuter par sous-ensembles, dans l'ordre : triage → lots docs (parallèles) → feature → revue
.vibe/batch/run-batch.sh --manifest .vibe/batch/tasks.issue-82.toml --only triage-issue-82
.vibe/batch/run-batch.sh --manifest .vibe/batch/tasks.issue-82.toml \
  --only docs-readme-structure,docs-rustdoc-complexity,docs-en-parity --parallel 3
.vibe/batch/run-batch.sh --manifest .vibe/batch/tasks.issue-82.toml --only feat-payload-node
.vibe/batch/run-batch.sh --manifest .vibe/batch/tasks.issue-82.toml --only review-issue-82-lots
```

Les tâches `write` produisent des worktrees sur branches `agent/batch-<id>` dans
`BATCH_ROOT/worktrees/<id>` : le mainteneur relit puis ouvre la MR (les agents ne
commitent/pushent jamais).

## Manifeste dédié — cas d'usage réels (2026-12-29)

`tasks.usecases.toml` : deux exemples bout-en-bout (`ex-ga-lineage`,
`ex-loop-export`, lancés en `--parallel 2`), une tâche docs
(`docs-domaines-usecases`, après les exemples) et une revue croisée
(`review-usecases-lots`, en dernier) :

```bash
.vibe/batch/run-batch.sh --manifest .vibe/batch/tasks.usecases.toml --dry-run --no-fetch
.vibe/batch/run-batch.sh --manifest .vibe/batch/tasks.usecases.toml --only ex-ga-lineage,ex-loop-export --parallel 2
.vibe/batch/run-batch.sh --manifest .vibe/batch/tasks.usecases.toml --only docs-domaines-usecases
.vibe/batch/run-batch.sh --manifest .vibe/batch/tasks.usecases.toml --only review-usecases-lots
```

## Manifeste dédié — priorités P1–P6 du lot 20 agents (2026-12-29)

`tasks.prio-p1p6.toml` + gabarit `prompts/fix-prio.md` : corrections des 15 MAJEUR
triés par priorité (voir note vault « Rapport 2026-12-29 — triage prioritaire lot 20
agents »). Protocole par lot : tests de repro qui échouent → perfs avant (hot paths
uniquement : io/serialization, shortest_path/algos, centrality) → fix minimal
fail-closed → suite complète (fmt, clippy `-D warnings`, tests `--all-features`, doc,
MSRV 1.89) → perfs après sur la même baseline → CHANGELOG EN/FR. Deux vagues :
vague 1 = 6 lots en parallèle (fichiers disjoints, flash, P=3) ; vague 2 =
`refacto-dedup-p6` seul en large, après merge de la vague 1 (touche `src/model.rs` et
`src/shortest_path.rs`). Lancer avec `TMPDIR` sur le disque large (`/tmp` a un quota) :

```bash
TMPDIR=$HOME/.cache/tmp .vibe/batch/run-batch.sh --manifest .vibe/batch/tasks.prio-p1p6.toml --dry-run --no-fetch
TMPDIR=$HOME/.cache/tmp .vibe/batch/run-batch.sh --manifest .vibe/batch/tasks.prio-p1p6.toml --no-fetch \
  --only fix-io-p1,fix-entropy-p2,fix-shortest-path-p2 --parallel 3 --max-budget 15
TMPDIR=$HOME/.cache/tmp .vibe/batch/run-batch.sh --manifest .vibe/batch/tasks.prio-p1p6.toml --no-fetch \
  --only fix-model-builder-p3,fix-docs-p4,fix-centrality-community-p5 --parallel 3 --max-budget 15
# après merge de la vague 1 sur master :
TMPDIR=$HOME/.cache/tmp .vibe/batch/run-batch.sh --manifest .vibe/batch/tasks.prio-p1p6.toml --no-fetch \
  --only refacto-dedup-p6 --parallel 1 --max-budget 5
```

## Hooks prek et CI

`.pre-commit-config.yaml` est compatible **prek 0.6.2** et pre-commit :

- `betterleaks-system` (v2.0.3), stages `pre-commit` + `manual` ;
- `batch-shell-syntax`, stages `pre-commit` + `manual` ;
- `batch-kit-tests`, stages `pre-push` + `manual`.

```bash
prek install
prek validate-config .pre-commit-config.yaml
prek run --all-files
prek run batch-kit-tests --stage pre-push
```

Le workflow `.github/workflows/tooling.yml` épingle `actions/checkout` par SHA,
vérifie les SHA-256 des binaires betterleaks/yq/prek, exécute `bash -n` et
`shellcheck` sur `doctor.sh` comme sur les autres scripts, puis le dry-run, les
hooks et les tests shim. Le doctor est couvert par ces tests shim ; la CI ne
l'exécute pas directement, car le job de dry-run est volontairement valide
**sans Vibe installé**. Le job `secrets-scan` scanne tout l'historique Git ; il
complète les hooks locaux, qui ne voient que les changements.
Les checksums protègent contre une compromission upstream, pas contre une PR qui
modifierait à la fois l'URL et le checksum dans son propre workflow ; une PR peut déjà
exécuter du code sur un runner éphémère, avec `contents: read` et sans secrets de fork.

## Tests et dépannage

`.vibe/batch/tests/test-kit.sh` exécute **32 cas E2E** avec shims `vibe`/`curl`/
`betterleaks`, **sans appel API** : nominal, échecs, budget conservateur, watchdog,
verrou précoce, dry-run isolé aux chemins réalistes, clé texte/binaire et permissions,
traversal, outils d'écriture, isolation Git readonly/write, exports Vibe minimisés ou
conservés sur option, preuves préservées après alerte, temporaire anti-symlink,
racines disjointes, redaction et scan bloquant. Les quatre derniers cas vérifient le
`doctor` nominal, la clé absente, les permissions trop ouvertes sans divulgation du
secret et Vibe absent, avec marqueur prouvant l'absence d'appel `curl`.
`KEEP_TEST_TMP=1` conserve les artefacts de debug.
Ces tests ne remplacent pas un smoke réel avec préflight curl, Vibe et betterleaks.

- `MISTRAL_API_KEY absente` → vérifier fichier, format, propriétaire et mode `600/400`.
- `préflight auth : HTTP 401` → clé révoquée/incorrecte ; aucun run n'a été lancé.
- `modèle non servi` / `sans prix` → ajuster `tasks.toml` et `.vibe/config.toml`.
- `GIT-DIRTY` → lire `WARNING-git-dirty.txt` ; ne pas éditer le dépôt pendant le lot.
- `COST-UNKNOWN` → vérifier `export.json` et les prix ; le lot reste en échec et le
  plafond de la tâche reste comptabilisé par prudence.
- `ARTIFACT-ERROR` → la réduction de l'export a échoué après le scan ; ce qui reste des
  bruts est conservé pour diagnostic et le lot reste en échec. Ne pas les diffuser.
- Worktrees conservés → `git worktree list`, puis revue avant `git worktree remove`.

## Modèle de menace (lecture honnête)

**Prévenu** : écriture via `write_file`/`edit` interdite en readonly ; worktree dédié
pour chaque run ; préflight avant dépenses ; plafonds coût/temps/tours et budget
cumulé ; verrou précoce ; exports Vibe minimisés par défaut ; aucun push/PR/merge automatique.

**Détecté puis bloqué** : modification Git pendant le run ; coût absent/excessif ;
timeout ; fuite de la clé API exacte avec redaction ; secrets betterleaks de confiance
`medium+` dans les artefacts bruts ; warnings de config Vibe consignés dans le summary.

**Risque résiduel assumé** : `bash` reste disponible au reviewer (cargo, grep…) et
tourne en auto-approve avec `MISTRAL_API_KEY` dans l'environnement hérité. Ce kit
n'est **pas une sandbox** : une instruction malveillante dans du code examiné pourrait
tenter une exfiltration. La sandbox réseau du même process est incompatible avec les
appels API. Utiliser une clé dédiée révocable, peu de privilèges, et un conteneur/VM
dédiée pour du code non fiable. GitHub secret scanning + push protection sont déjà
activés sur ce repo (vérifié via API le 2026-12-28).
