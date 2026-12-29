# Rejouer le workflow batch Vibe sur une nouvelle machine

Ce guide réinstalle le workflow **personnel** de revue batch de mirt-core avec
Vibe. Il ne définit ni contrat commun multi-agents, ni adaptateur Claude/Codex,
ni nouvelle sandbox : il documente la reprise d’un outillage existant et ses
vérifications préalables.

Le chemin de référence est :

```text
clone du dépôt → installation des outils → clé API locale → doctor hors ligne
→ dry-run et tests shim → smoke réel payant → lot complet → revue humaine / MR
```

## 1. Récupérer la bonne révision

Après fusion de la MR sur `master` :

```bash
git clone https://github.com/Ciriol/mirt.git
cd mirt
git switch master
git pull --ff-only
```

Avant fusion, si la branche de travail est publiée, remplacer les deux dernières
commandes par :

```bash
git switch agent/feat-batch-hardening
```

Vérifier que les fichiers nécessaires aux worktrees sont bien versionnés et
propres :

```bash
git ls-files .vibe/config.toml .vibe/agents
git status --short -- .vibe/config.toml .vibe/agents
```

La seconde commande ne doit rien afficher. Un run réel refuse de démarrer si la
configuration projet ou les profils d’agents ont des changements non commités.

## 2. Installer les prérequis

La cible de référence est **Linux avec outils GNU**. Les versions ci-dessous sont
celles constatées sur la machine de référence ; sauf mention contraire, ce ne sont
pas des versions minimales garanties.

| Outil | Rôle | Référence |
|---|---|---|
| `bash` | scripts du kit | **>= 5.2**, obligatoire |
| `jq`, `git` | manifeste, métriques, worktrees | requis |
| `yq` de Mike Farah (**Go**) | lecture TOML/YAML | 4.54.1 local, 4.55.1 en CI |
| `curl` | préflight authentifié du run réel | requis |
| `python3` | redaction et minimisation des artefacts | requis |
| `flock`, `timeout` | verrou et watchdog | requis |
| `stat`, `realpath` GNU | permissions et chemins canoniques | options GNU `-c` et `-m` requises |
| `grep`, `sed`, `awk`, `diff`, `xargs`, `mktemp`, `id` | outils Unix du kit | requis |
| `betterleaks` | scan indépendant des artefacts | 2.0.3 |
| `testwash` | guard TESTWASH anti test-washing (mode write) | 0.21.0, requis en write |
| `vibe` | runs headless | 3.2.9 testée |
| `prek` | hooks locaux | 0.6.2, optionnel pour un run |
| `shellcheck` | analyse statique | optionnel, avertissement dans le doctor |

`prek` et `shellcheck` absents ne font pas échouer le doctor. En revanche, tout
outil marqué requis et absent produit un échec. Rust/`cargo` n’est pas contrôlé
par le doctor : installer la toolchain du projet, **MSRV 1.89**, si les gabarits
choisis doivent compiler ou tester le code.

### Repères pour Arch Linux x86_64

Adapter les paquets à une autre distribution. L’installation elle-même utilise le
réseau ; ce n’est pas le diagnostic, qui ne contacte pas l’API Mistral.

```bash
sudo pacman -S bash jq git curl python3 util-linux coreutils \
  grep sed gawk diffutils findutils go-yq prek uv
# Optionnel : sudo pacman -S shellcheck

export PATH="$HOME/.local/bin:$PATH"
# Installation décrite sur la machine de référence :
uv tool install 'mistral-vibe==3.2.9'
```

Pour `betterleaks` 2.0.3, la release Linux x64 et son SHA-256 sont épinglés dans
`.github/workflows/tooling.yml`. Reprise de cette référence :

```bash
curl -fsSL -o /tmp/betterleaks-2.0.3.tar.gz \
  https://github.com/betterleaks/betterleaks/releases/download/v2.0.3/betterleaks_2.0.3_linux_x64.tar.gz
printf '%s  %s\n' \
  '08300905d9c526a19712779ba05084a734ed9fdcc633da72a8ec4a708a6ba2ac' \
  '/tmp/betterleaks-2.0.3.tar.gz' | sha256sum -c -
tar xzf /tmp/betterleaks-2.0.3.tar.gz -C /tmp betterleaks
install -Dm0755 /tmp/betterleaks "$HOME/.local/bin/betterleaks"
```

Pour `testwash` 0.21.0 (guard TESTWASH, requis en mode write ; release Linux x64 et
SHA-256 épinglés dans `.github/workflows/tooling.yml`) :

```bash
curl -fsSL -o /tmp/testwash-0.21.0.tar.gz \
  https://github.com/Echolonius/testwash/releases/download/v0.21.0/testwash-linux-x86_64.tar.gz
printf '%s  %s\n' \
  'e483ba7d0c2303d6d5bfcc25cfe09b41af2f7c00d0141d8b56875234c9304a00' \
  '/tmp/testwash-0.21.0.tar.gz' | sha256sum -c -
tar xzf /tmp/testwash-0.21.0.tar.gz -C /tmp testwash
install -Dm0755 /tmp/testwash "$HOME/.local/bin/testwash"
```

Vérifier au minimum :

```bash
bash --version | head -1
yq --version
vibe --version
vibe -p --help
betterleaks --version
```

Le `yq` attendu est bien celui de `https://github.com/mikefarah/yq/`, pas un
wrapper Python homonyme. Le doctor contrôle aussi les flags headless Vibe
utilisés par le kit.

## 3. Distinguer le versionné de l’état local

| Élément | Emplacement | Rejeu sur une autre machine |
|---|---|---|
| Modèles et prix projet | `.vibe/config.toml` | versionné, récupéré par Git |
| Profils d’agents | `.vibe/agents/*.toml` | versionnés, récupérés par Git |
| Orchestrateur, gardes, doctor | `.vibe/batch/*.sh` | versionnés, récupérés par Git |
| Manifeste et prompts | `.vibe/batch/tasks.toml`, `prompts/` | versionnés, récupérés par Git |
| Tests et hooks | `.vibe/batch/tests/`, `.pre-commit-config.yaml` | versionnés |
| Configuration Vibe utilisateur | `~/.vibe/` | **non copiée** par ce guide |
| Clé API | `~/.secrets/mistral-api.env` ou environnement | **à recréer localement** |
| Rapports et worktrees de runs | `~/.cache/mirt-batch*` | **non copiés**, utiliser une racine neuve |
| Clés sops/age éventuelles | emplacement local choisi | **à reconfigurer séparément** |

Une configuration dans `~/.vibe/` peut modifier le comportement global de Vibe ;
elle n’est pas un artefact du dépôt. Pour un rejeu comparable, inventorier les
personnalisations utiles sans copier de sessions, jetons ou secrets. Le projet
`.vibe/config.toml`, lui, fait bien partie du workflow versionné.

## 4. Créer la clé API locale

Créer une clé dédiée et révocable dans la console Mistral. Comme le kit utilise
`VIBE_AUTH_MECHANISM=api_key`, les runs batch consomment les crédits API La
Plateforme, pas le quota de l’abonnement CLI interactif.

Dans **bash**, cette méthode évite de mettre la clé dans l’historique :

```bash
install -d -m 700 "$HOME/.secrets"
read -rsp 'Clé API Mistral : ' MISTRAL_API_KEY; printf '\n'
printf 'MISTRAL_API_KEY=%s\n' "$MISTRAL_API_KEY" \
  > "$HOME/.secrets/mistral-api.env"
unset MISTRAL_API_KEY
chmod 600 "$HOME/.secrets/mistral-api.env"
```

Le fichier doit appartenir à l’utilisateur courant et être en mode `600` ou
`400`. Ne pas l’ajouter à Git et ne pas le placer dans `~/.vibe/.env`, ce qui
pourrait aussi basculer l’interactif sur la facturation API. Une alternative est
d’exporter `MISTRAL_API_KEY` dans le shell qui lance le lot.

Formats acceptés par le run réel : `MISTRAL_API_KEY=...`,
`export MISTRAL_API_KEY=...`, espaces autour de `=`, guillemets, CRLF ou token
nu. Le fichier n’est jamais `source`. Un fichier chiffré sops+age est possible via
`MISTRAL_API_ENV_FILE` et `SOPS_AGE_KEY_FILE` ; dans ce cas, installer aussi
`sops` et reconstruire localement la clé age.

## 5. Exécuter le doctor sans appel API

Depuis la racine du clone :

```bash
.vibe/batch/doctor.sh
printf 'rc=%s\n' "$?"
```

Le doctor vérifie les commandes, les flags Vibe, Git, les chemins, la présence et
les métadonnées de la clé, puis valide le manifeste avec un dry-run dans une
racine temporaire.

Garanties et limites explicites :

- **aucun appel API** et aucun `curl` de préflight ;
- **contenu de la clé non lu** : pas de `cat`, `grep`, `source` ou parser sur le
  fichier pendant ce contrôle ;
- validité distante de la clé et disponibilité distante des modèles **non testées** ;
- prix distants, configuration globale `~/.vibe`, Rust/`cargo` et sops non validés ;
- code de sortie `0` si aucun échec, même avec avertissements ; `1` sinon.

Variables utiles : `BATCH_ROOT`, `MISTRAL_API_ENV_FILE`, `MANIFEST` et
`VIBE_CONFIG`. Un manifeste alternatif se passe avec `--manifest F`.

## 6. Valider sans consommer de crédits API

Afficher les commandes qui seraient lancées :

```bash
.vibe/batch/run-batch.sh --dry-run --no-fetch
```

Ce dry-run ne demande ni clé, ni réseau, ni Vibe et utilise une racine temporaire
jetable. Exécuter ensuite les tests avec shims :

```bash
.vibe/batch/tests/test-kit.sh
```

Résultat attendu pour cette révision : **32 ok, 0 échoué(s)**. Ces tests ne
contactent pas l’API réelle et couvrent notamment le doctor, les gardes Git, les
budgets, les fuites de clé factices et la minimisation des exports.

Hooks facultatifs :

```bash
prek validate-config .pre-commit-config.yaml
prek run --all-files
prek run batch-kit-tests --stage pre-push
```

`prek` peut initialiser son cache de hooks au premier usage ; cela ne constitue
pas une validation de la clé Mistral.

## 7. Faire un smoke réel, payant et limité

Cette étape est la **seule** qui valide de bout en bout la clé distante, les
modèles servis, Vibe et betterleaks. Elle effectue un préflight authentifié sur
`/v1/models`, puis un vrai run facturé.

```bash
export BATCH_ROOT="$HOME/.cache/mirt-batch-smoke-$(date +%Y%m%d-%H%M%S)"
.vibe/batch/run-batch.sh --no-fetch --only review-validation \
  --parallel 1 --max-budget 5
```

Utiliser une racine neuve évite de réutiliser un ledger ou d’anciens worktrees.
Inspecter ensuite :

```bash
cat "$BATCH_ROOT/last-summary.md"
jq . "$BATCH_ROOT/runs/review-validation/summary.json"
less "$BATCH_ROOT/runs/review-validation/answer.md"
less "${BATCH_ROOT%/}-betterleaks.log"
```

Le résultat attendu est `rc=0`, `guard=ok` et un coût dans la limite choisie. En
cas de `KEY-LEAK` ou d’alerte de secret, ne pas diffuser les artefacts conservés
pour forensics et révoquer/régénérer la clé concernée.

## 8. Lancer le lot complet et exploiter les rapports

Après un smoke concluant :

```bash
export BATCH_ROOT="$HOME/.cache/mirt-batch-$(date +%Y%m%d-%H%M%S)"
.vibe/batch/run-batch.sh --no-fetch --parallel 4 --max-budget 100
```

Dans le manifeste actuel, 100 $ correspond à la somme des 20 plafonds de 5 $ ;
sans `--max-budget`, cette somme est justement le défaut. Choisir explicitement
un plafond adapté à son budget : des tâches peuvent être skippées lorsque la
réserve cumulative ne suffit plus.

Livrables principaux :

```text
$BATCH_ROOT/last-summary.md                 synthèse, coût et scan
$BATCH_ROOT/runs/<id>/answer.md             rapport de la tâche
$BATCH_ROOT/runs/<id>/summary.json          rc, garde, durée, tokens, SHA de base
$BATCH_ROOT/cost-ledger.jsonl               réservations et coûts réels
${BATCH_ROOT%/}-betterleaks.log             scan externe à la racine scannée
```

Aucun commit, push ou merge n’est automatique. Les conclusions et corrections
passent par une revue humaine et une MR, selon `AGENTS.md`.

## 9. Mettre à jour et réutiliser

```bash
git switch master
git pull --ff-only
.vibe/batch/doctor.sh
.vibe/batch/run-batch.sh --dry-run --no-fetch
```

Après toute mise à jour de Vibe, des outils, des profils, du manifeste ou des
prix, rejouer le doctor et les tests shim. Vérifier périodiquement les prix dans
`.vibe/config.toml` contre la console Mistral. Sur une branche agent, faire les
pull/rebase explicitement ; ne jamais pousser directement sur `master`.

Ne pas lancer deux lots sur le même `REPO_ROOT`, même avec des `BATCH_ROOT`
différents : les verrous internes de `git worktree` restent partagés. Ne pas
modifier le checkout principal pendant un run.

## 10. Dépannage

| Message | Action |
|---|---|
| `commande requise absente : …` | installer l’outil ou corriger `PATH`, puis relancer le doctor |
| `bash >= 5.2 requis` | installer un bash récent ; le bash 3.2 de macOS ne suffit pas |
| `stat GNU` / `realpath GNU` | utiliser les outils GNU ; la cible de référence est Linux |
| `yq (Go) introuvable` | installer le `yq` de Mike Farah, pas le wrapper Python |
| `flag Vibe requis absent` | mettre Vibe à jour ; 3.2.9 est la version testée |
| `.vibe/config.toml … changements non commités` | committer via la branche/MR prévue ou restaurer les fichiers |
| `BATCH_ROOT … doivent être disjoints` | choisir une racine hors du dépôt et qui n’en est pas l’ancêtre |
| `fichier de clé absent` | créer le fichier local ou exporter `MISTRAL_API_KEY` |
| `attendre 600 ou 400` | corriger `chmod` et le propriétaire, sans afficher le contenu |
| `dry-run du manifeste en échec` | lire le journal indenté : tâche, prompt, agent, modèle et prix |
| `préflight auth : HTTP 401` | clé distante invalide ; le doctor hors ligne ne pouvait pas le détecter |
| `modèle non servi par cette clé` | ajuster le modèle ou les droits de la clé, puis refaire un smoke |
| `GIT-DIRTY` | lire `WARNING-git-dirty.txt` et ne pas éditer le dépôt pendant le lot |
| `COST-UNKNOWN`, `TIMEOUT`, alerte betterleaks | consulter `.vibe/batch/README.md` ; le lot reste fail-closed |

## Référence complémentaire

- [README du kit batch](../.vibe/batch/README.md) : architecture, gardes, variables
  et modèle de menace.
- [Configuration des hooks](../.pre-commit-config.yaml) et
  [workflow CI](../.github/workflows/tooling.yml) : versions et checksums épinglés.
