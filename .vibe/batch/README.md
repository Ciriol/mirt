# Kit batch multi-agents — mirt-core

Workflows **batch parallélisés** sur l'**API Mistral (La Plateforme)**, pour ne pas
consommer le quota de l'abonnement CLI Vibe réservé à l interactif. Revue de code,
génération de tests, documentation, refactoring — chaque tâche est un run headless
`vibe -p` isolé, avec plafond de coût, et **rien ne merge sans revue humaine (MR)**.

## Principe

- Sessions **interactives** (ce CLI) → abonnement CLI (auth OIDC), inchangé.
- Runs **batch** → `MISTRAL_API_KEY` exportée + `vibe -p` (le mode programmatic honore
  la clé API même quand l'interactif est en OIDC) → crédits **API La Plateforme**.
- Parallélisme = processus `vibe -p` indépendants lancés via `xargs -P`.
- Chaque run est borné : `--max-price`, `--max-tokens` (optionnel), `--max-turns`,
  `--time-limit`, et trace son coût dans `export.json` (`--output-dir`).

## Fichiers

```
.vibe/
├── config.toml              # prix des modèles (rend --max-price opérationnel)
├── agents/
│   ├── reviewer.toml        # revue read-only        → mistral-large-4-0
│   ├── testgen.toml         # génération de tests     → mistral-5-0-flash
│   ├── docs.toml            # documentation           → mistral-5-0-nano
│   └── refactor.toml        # refactoring borné       → mistral-large-4-0
└── batch/
    ├── run-batch.sh         # orchestrateur (manifeste → jobs → xargs -P → agrégation)
    ├── run-one.sh           # exécution d'une tâche (prompt, workdir, gardes, métriques)
    ├── common.sh            # fonctions partagées
    ├── tasks.toml           # manifeste (lot 1 : 20 tâches read-only)
    ├── prompts/             # gabarits de prompts ({{VARIABLE}})
    └── README.md            # ce fichier
```

Les profils d'agents épinglent leur modèle par défaut (`active_model`) ; le manifeste
peut le surcharger par tâche (`model = ...`), passé via `--model`.

## Prérequis (une fois)

1. **Clé API** : créer une clé dans console.mistral.ai (La Plateforme), puis la mettre
   dans `~/.secrets/mistral-api.env` (chmod 600) :
   ```bash
   mkdir -p ~/.secrets && chmod 700 ~/.secrets
   printf 'MISTRAL_API_KEY=<ta-clé>\n' > ~/.secrets/mistral-api.env
   chmod 600 ~/.secrets/mistral-api.env
   ```
   **Ne pas la mettre dans `~/.vibe/.env`** : cela basculerait aussi les sessions
   interactives sur la facturation API. L'orchestrateur **parse** ce fichier ligne à
   ligne (il ne le `source` jamais — un source exécute le contenu et peut afficher la
   clé dans les messages d'erreur). Formats acceptés : `MISTRAL_API_KEY=<clé>`
   (guillemets tolérés) ou le **token nu** sur la première ligne non vide/non
   commentaire. Alternative : exporter `MISTRAL_API_KEY` dans le shell.
2. **Modèles** : vérifier que les modèles référencés (`mistral-large-4-0`,
   `mistral-5-0-flash`, `mistral-5-0-nano`, `mistral-medium-latest`) sont bien servis
   par ta clé API (le catalogue API peut différer de celui du plan CLI). Sinon, ajuster
   `model` dans `tasks.toml` et les entrées `[[models]]` de `.vibe/config.toml`.
3. **Prix** : les prix dans `.vibe/config.toml` sont **indicatifs** (2026-12-28) — à
   confirmer dans la console et ajuster. Sans prix déclarés, `--max-price` ne peut pas
   plafonner un modèle du catalogue.

## Utilisation

```bash
# Prévisualiser sans rien lancer (aucune clé requise)
.vibe/batch/run-batch.sh --dry-run

# Lancer tout le lot 1 (20 revues read-only, 4 parallèles)
.vibe/batch/run-batch.sh

# Sous-ensemble / réglages
.vibe/batch/run-batch.sh --only review-date,audit-ci --parallel 2
.vibe/batch/run-batch.sh --parallel 8
```

Résultats dans `~/.cache/mirt-batch/` (surchargeable via `BATCH_ROOT`) :

```
runs/<id>/
├── prompt.md          # prompt rendu (gabarit + variables)
├── answer.md          # LIVRABLE : rapport/réponse finale de l'agent
├── export.json        # usage tokens + coût + stop reason (Vibe)
├── stderr.log         # warnings de config Vibe éventuels
├── summary.json       # rc, durée, coût, tokens, garde
└── WARNING-git-dirty.txt   # seulement si la garde readonly s'est déclenchée
last-summary.md        # tableau agrégé du lot + totaux coût/tokens
```

## Sécurité

Les runs headless utilisent `--approval-policy auto-approve` (un headless ne peut pas
répondre aux prompts). Les garde-fous sont donc structurels :

- **Whitelist d'outils** dans chaque profil (`.vibe/agents/`) : `reviewer` n'a pas
  `write_file`/`edit`.
- **Garde git** : en mode `readonly`, le `git status --porcelain` d'après-run est comparé
  à une baseline d'avant-lot ; toute modification du working tree déclenche
  `WARNING-git-dirty.txt`. Limite honnête : `bash` reste disponible au reviewer (cargo,
  rg) et pourrait théoriquement écrire via redirection — la garde détecte, elle n'empêche
  pas. Les rapports sont de toute façon relus avant toute action.
- **Worktree isolé** en mode `write` : branche `agent/batch-<id>` créée depuis
  `origin/master`, dans `BATCH_ROOT/worktrees/<id>` — le working tree principal n'est
  jamais touché. L'agent ne commit ni ne push (consigne dans son profil).
- **Gate humain** : aucun run ne push, ne crée de PR, ne merge. La revue et le merge
  restent manuels, via le workflow MR du projet.
- **Plafonds** : `--max-price` par tâche (défaut lot 1 : 5 $) + `--time-limit` (45 min)
  + `--max-turns` (60).

## Ajouter des tâches

Dans `tasks.toml`, ajouter un bloc `[[tasks]]` :

```toml
[[tasks]]
id = "testgen-date"
agent = "testgen"
model = "mistral-5-0-flash"        # optionnel si identique au défaut
prompt = "prompts/mon-gabarit.md"  # relatif à .vibe/batch/
mode = "write"                     # readonly (défaut) ou write (worktree + branche)
max_price = 3.0                    # optionnel si identique au défaut
vars = { TARGET = "src/date.rs", FOCUS = "trous de couverture des helpers Result" }
```

Variables disponibles dans les gabarits : `{{TASK_ID}}`, `{{REPO_ROOT}}` + celles de
`vars`. Lots suggérés (roadmap robustesse) :

- **Lot 2 — tests** (mode `write`) : trous de couverture llvm-cov (94,57 % regions),
  stress tests proptest par algorithme.
- **Lot 3 — refactoring** (mode `write`) : A1b (migration des ~47 bypass
  `get_mut().add_child(...)`), suites de l'audit de généralisation.

Note : en mode `write`, le worktree est créé depuis `origin/master` — le kit doit donc
être **mergé** pour que les profils `.vibe/agents/` y soient présents (le run passe
`--trust` pour charger la config projet du worktree).

## Dépannage

- `ERREUR: MISTRAL_API_KEY absente` → créer le fichier de clé (voir Prérequis).
- `agent inconnu` / erreur de config au démarrage du run → lire `runs/<id>/stderr.log` ;
  un profil invalide est signalé nommément (fichier + champ fautif).
- Coût non plafonné → vérifier que le modèle a des prix dans `.vibe/config.toml`.
- Nettoyer les worktrees : `git worktree list` puis `git worktree remove <path>` ;
  supprimer les branches `agent/batch-*` devient utile après merge.

## Version de Vibe requise

Les runs réels exigent un vibe récent avec les flags headless batch
(`--prompt-file`, `--max-price`, `--max-turns`, `--time-limit`, `--output-dir`,
`--approval-policy`, `--model`, `--trust`) — **testé avec vibe 3.2.9**.
`run-batch.sh` vérifie ces flags au lancement et refuse de tourner sinon.
Le `--dry-run` fonctionne sans vibe installé.

## Codes de sortie

- `run-one.sh` : code de sortie réel de la tâche (255 mappé sur 254 pour ne pas
  stopper xargs ; une fuite de clé force 1).
- `run-batch.sh` : **0 si toutes les tâches ont réussi** (summary présent,
  `exit_code == 0`, pas de `KEY-LEAK`) ; **1 sinon** (tâche en échec, summary
  manquant, fuite de clé, ou xargs en erreur). Le tableau `last-summary.md`
  détaille chaque tâche.

## Modèle de menace (lecture honnête)

Ce qui est **prévenu** : écriture via `write_file`/`edit` bloquée par la
whitelist du profil reviewer (constaté en run réel : `Tool call denied:
file_system.write_file`) ; worktree isolé en mode `write` ; plafonds
coût/temps/tours ; aucun push/PR/merge automatique.

Ce qui est **détecté après coup** : modification du working tree en readonly
(garde git) ; **présence de la clé API dans les artefacts du run** (scan
`grep -rF` → guard `KEY-LEAK` + échec global) ; warnings de config vibe dans
stderr (champ `config_warnings` du summary).

**Risque résiduel assumé** : `bash` reste disponible au reviewer (cargo, rg…)
et tourne en auto-approve avec `MISTRAL_API_KEY` dans l'environnement hérité —
une instruction malveillante dans du code examiné pourrait tenter une
exfiltration. La sandbox réseau (`bwrap --unshare-net`) est **incompatible**
avec les appels API du modèle (même process). Recommandations : utiliser une
**clé API dédiée** au batch (révocable séparément), la **révoquer/régénérer**
si une alerte KEY-LEAK survient, et ne pas faire reviewer du **code non fiable**
sans conteneur/VM dédiée. GitHub **secret scanning + push protection** sont
déjà activés sur ce repo (vérifié via API le 2026-12-28).

## Couche anti-fuite de secrets (prek + betterleaks + CI)

- **Hook local** : `.pre-commit-config.yaml` (compatible prek et pre-commit)
  référence le hook officiel `betterleaks-system` (rev `v2.0.3`) — scanne les
  fichiers stagés. Activation : `prek install` (requiert le binaire
  `betterleaks` dans le PATH).
- **Côté serveur (garantie « tout ce qui est push »)** : job `secrets-scan` de
  `.github/workflows/tooling.yml` — scan de **tout l'historique git**
  (`betterleaks git`) sur chaque push et PR, betterleaks épinglé (v2.0.3).
- **GitHub** : secret scanning + push protection déjà activés sur le repo
  (vérifié via API le 2026-12-28) ; validity checks et détection « non-provider
  patterns » désactivés (durcissement optionnel dans Settings → Advanced
  Security).
- **Sorties d'agents batch** : scan de fuite de clé intégré à `run-one.sh`
  (voir Modèle de menace) — complément des scanners git, qui ne voient pas les
  artefacts de run hors repo.
- **Chiffrement au repos (sops + age)** : `load_api_key` détecte un fichier
  chiffré sops (valeurs `ENC[...]` / métadonnées `sops_*`) et le déchiffre à la
  volée via `sops -d` — le plaintext ne touche jamais le disque. Pour chiffrer
  ton fichier de clé (une fois, avec ta clé age) :
  ```bash
  age-keygen -o ~/.secrets/age-key.txt        # garde cette clé privée précieusement
  sops --encrypt --input-type env --output-type env \
       --age "$(grep '^# public key:' ~/.secrets/age-key.txt | awk '{print $NF}')" \
       ~/.secrets/mistral-api.env > ~/.secrets/mistral-api.env.sops
  export MISTRAL_API_ENV_FILE=~/.secrets/mistral-api.env.sops
  export SOPS_AGE_KEY_FILE=~/.secrets/age-key.txt   # requis à chaque run batch
  ```
  Testé avec clé age jetable : extraction OK, erreur propre et explicite sans
  la clé. Les formats plaintext (préfixé / token nu) restent supportés.
- **Tests du kit** : `.vibe/batch/tests/test-kit.sh` (shim vibe, sans API) —
  chemin nominal, échec de tâche, détection de fuite de clé, dry-run sans vibe.
  Exécuté en CI (job `batch-kit-tests`) et localement.
