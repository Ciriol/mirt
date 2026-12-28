#!/usr/bin/env bash
# run-batch.sh — orchestrateur du kit batch multi-agents mirt.
# Lit le manifeste TOML (tasks.toml), prépare un job par tâche, lance les runs
# vibe -p en parallèle (xargs -P), puis agrège coûts/tokens/résultats.
#
# Usage :
#   run-batch.sh [--dry-run] [--parallel N] [--only id1,id2] [--manifest F] [--no-fetch]
#
# Variables d'environnement :
#   BATCH_ROOT            racine des runs (défaut: ~/.cache/mirt-batch)
#   MISTRAL_API_ENV_FILE  fichier de clé API (défaut: ~/.secrets/mistral-api.env)
#   MANIFEST              manifeste TOML (défaut: .vibe/batch/tasks.toml)
#
# Sécurité : les runs utilisent --approval-policy auto-approve (mode headless).
# Les garde-fous sont : whitelist d'outils dans les profils .vibe/agents/,
# garde git (détection de modification du working tree en mode readonly),
# worktree isolé par tâche en mode write, et revue humaine obligatoire via MR.
set -euo pipefail

# shellcheck source=/dev/null # chemin dynamique : common.sh est à côté de ce script
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/common.sh"

usage() {
  cat <<'EOF'
Usage : run-batch.sh [--dry-run] [--parallel N] [--only id1,id2] [--manifest F] [--no-fetch]

  --dry-run     affiche les commandes qui seraient exécutées, sans rien lancer
  --parallel N  nombre de runs simultanés (défaut 4)
  --only LIST   ne lance que les tâches listées (ids séparés par des virgules)
  --manifest F  manifeste TOML alternatif (défaut : tasks.toml à côté du script)
  --no-fetch    ne fait pas de git fetch origin avant les runs
  -h, --help    cette aide

Prérequis : clé API Mistral dans ~/.secrets/mistral-api.env (chmod 600) ou
MISTRAL_API_KEY exportée. Voir README.md pour le détail.
EOF
}

PARALLEL=4
DRY_RUN=0
ONLY=""
DO_FETCH=1
while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run)  DRY_RUN=1; shift ;;
    --parallel) PARALLEL="${2:?--parallel attend une valeur}"; shift 2 ;;
    --only)     ONLY="${2:?--only attend une liste}"; shift 2 ;;
    --manifest) MANIFEST="${2:?--manifest attend un fichier}"; shift 2 ;;
    --no-fetch) DO_FETCH=0; shift ;;
    -h|--help)  usage; exit 0 ;;
    *)          die "option inconnue: $1 (voir --help)" ;;
  esac
done

need_cmd jq
need_cmd git
[[ -x "$YQ" ]] || command -v "$YQ" >/dev/null 2>&1 || die "yq (Go) introuvable"
[[ -f "$MANIFEST" ]] || die "manifeste introuvable: $MANIFEST"

mkdir -p "$BATCH_ROOT/jobs" "$BATCH_ROOT/runs"

# --- parsing du manifeste (TOML -> JSON via yq, puis jq) ---
"$YQ" -p=toml -o=json '.' "$MANIFEST" > "$BATCH_ROOT/manifest.json" \
  || die "manifeste TOML invalide: $MANIFEST"
jq -e '.tasks | type == "array" and length > 0' "$BATCH_ROOT/manifest.json" >/dev/null \
  || die "le manifeste doit contenir un tableau [[tasks]] non vide"

# Fusion defaults + tâche (la tâche gagne), puis validation des champs requis.
jq -c '(.defaults // {}) as $d | .tasks[] | ($d + .)
       | if (.id | type) != "string" or .id == "" then error("tâche sans id")
         elif (.agent | type) != "string" or .agent == "" then error("tâche \(.id): agent manquant")
         elif (.prompt | type) != "string" or .prompt == "" then error("tâche \(.id): prompt manquant")
         elif (.model | type) != "string" or .model == "" then error("tâche \(.id): model manquant (ni dans la tâche ni dans [defaults])")
         elif (.max_turns | type) != "number" then error("tâche \(.id): max_turns manquant")
         elif (.time_limit | type) != "number" then error("tâche \(.id): time_limit manquant")
         elif (.max_price | type) != "number" then error("tâche \(.id): max_price manquant")
         else . end' "$BATCH_ROOT/manifest.json" > "$BATCH_ROOT/jobs/all.jsonl" \
  || die "manifeste invalide (champs requis manquants) — voir message ci-dessus"

ids=()
while IFS= read -r job; do
  id="$(jq -r '.id' <<<"$job")"
  jq '.' <<<"$job" > "$BATCH_ROOT/jobs/$id.json"
  ids+=("$id")
done < "$BATCH_ROOT/jobs/all.jsonl"
log "manifeste: ${#ids[@]} tâche(s) : ${ids[*]}"

# --- filtre --only ---
if [[ -n "$ONLY" ]]; then
  keep=()
  IFS=',' read -ra wanted <<<"$ONLY"
  for id in "${ids[@]}"; do
    for w in "${wanted[@]}"; do
      [[ "$id" == "$w" ]] && keep+=("$id") && break
    done
  done
  ids=("${keep[@]}")
  [[ ${#ids[@]} -gt 0 ]] || die "aucune tâche ne correspond à --only $ONLY"
  log "filtre --only: ${ids[*]}"
fi

# --- dry-run : afficher sans exécuter ---
if [[ "$DRY_RUN" == "1" ]]; then
  for id in "${ids[@]}"; do
    j="$BATCH_ROOT/jobs/$id.json"
    log "--- $id ---"
    printf 'workdir: %s\n' "$([[ "$(jq -r '.mode // "readonly"' "$j")" == "write" ]] && echo "$BATCH_ROOT/worktrees/$id (worktree, branche agent/batch-$id)" || echo "$REPO_ROOT")"
    printf 'VIBE_AUTH_MECHANISM=api_key vibe -p --prompt-file <rendu de %s> --agent %s --model %s --max-turns %s --time-limit %s --max-price %s --approval-policy auto-approve --trust --output-dir %s/runs/%s\n' \
      "$(jq -r '.prompt' "$j")" "$(jq -r '.agent' "$j")" "$(jq -r '.model' "$j")" \
      "$(jq -r '.max_turns' "$j")" "$(jq -r '.time_limit' "$j")" "$(jq -r '.max_price' "$j")" \
      "$BATCH_ROOT" "$id"
  done
  log "dry-run terminé — aucune clé API requise, aucun run lancé"
  exit 0
fi

# --- capacités vibe requises pour les runs réels (le dry-run n'en a pas besoin) ---
need_cmd vibe
VIBE_HELP="$(vibe -p --help 2>&1)"
for flag in --prompt-file --max-price --max-turns --time-limit --output-dir --approval-policy --model --trust; do
  grep -q -- "$flag" <<<"$VIBE_HELP" \
    || die "vibe ne supporte pas le flag $flag — version requise : vibe récent avec flags headless batch (testé avec vibe 3.2.9)"
done
log "$(vibe --version 2>/dev/null | head -1) : flags headless requis présents"

# --- exécution réelle ---
load_api_key
if [[ "$DO_FETCH" == "1" ]]; then
  git -C "$REPO_ROOT" fetch origin --quiet || log "git fetch a échoué (on continue avec les refs locales)"
fi

# Baseline git pour la garde readonly (détecte toute modification du working tree).
git -C "$REPO_ROOT" status --porcelain > "$BATCH_ROOT/baseline-git-status.txt"

export BATCH_ROOT REPO_ROOT KIT_DIR
log "lancement de ${#ids[@]} tâche(s) en parallèle (P=$PARALLEL) — BATCH_ROOT=$BATCH_ROOT"
XARGS_RC=0
printf '%s\n' "${ids[@]}" | xargs -P "$PARALLEL" -I{} bash "$KIT_DIR/run-one.sh" {} || XARGS_RC=$?
log "xargs terminé (rc=$XARGS_RC)"

# --- agrégation ---
log "agrégation des résultats"
summary_md="$BATCH_ROOT/last-summary.md"
{
  echo "# Résumé du lot batch — $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo
  echo "| tâche | agent | modèle | mode | rc | durée (s) | coût ($) | tokens | garde |"
  echo "|---|---|---|---|---|---|---|---|---|"
  for id in "${ids[@]}"; do
    s="$BATCH_ROOT/runs/$id/summary.json"
    [[ -f "$s" ]] || { echo "| $id | - | - | - | - | - | - | - | PAS DE RÉSUMÉ |"; continue; }
    jq -r '[.id, .agent, .model, .mode, (.exit_code|tostring), (.duration_s|tostring), (.cost_usd // "?"), (.total_tokens // "?"), .guard] | @tsv' "$s" \
      | awk -F'\t' '{printf "| %s | %s | %s | %s | %s | %s | %s | %s | %s |\n", $1,$2,$3,$4,$5,$6,$7,$8,$9}'
  done
  echo
  summaries=()
  for id in "${ids[@]}"; do
    [[ -f "$BATCH_ROOT/runs/$id/summary.json" ]] && summaries+=("$BATCH_ROOT/runs/$id/summary.json")
  done
  if [[ ${#summaries[@]} -gt 0 ]]; then
    jq -s '"Totaux du lot : \(length) run(s), \(map(select(.exit_code == 0)) | length) ok, coût total = \((map(.cost_usd | select(. != "" and . != null) | tonumber?) | add // 0)) $, tokens totaux = \((map(.total_tokens | select(. != "" and . != null) | tonumber?) | add // 0))"' \
      "${summaries[@]}"
  else
    echo "Totaux : indisponibles (pas de summary.json)"
  fi
} > "$summary_md"
cat "$summary_md"
log "résumé écrit dans $summary_md"
log "rapports individuels : $BATCH_ROOT/runs/<id>/answer.md (+ export.json, stderr.log, prompt.md)"

# --- code de sortie global : échec si au moins une tâche a échoué ---
failures=0
for id in "${ids[@]}"; do
  s="$BATCH_ROOT/runs/$id/summary.json"
  if [[ ! -f "$s" ]]; then
    log "ÉCHEC: $id — pas de summary.json"
    failures=$((failures+1))
    continue
  fi
  rc=$(jq -r '.exit_code // 99' "$s")
  guard=$(jq -r '.guard // "?"' "$s")
  if [[ "$rc" != "0" || "$guard" == "KEY-LEAK" ]]; then
    log "ÉCHEC: $id (rc=$rc guard=$guard)"
    failures=$((failures+1))
  fi
done
if [[ $failures -gt 0 || $XARGS_RC -ne 0 ]]; then
  log "LOT EN ÉCHEC : $failures tâche(s) en échec, xargs rc=$XARGS_RC"
  exit 1
fi
log "LOT OK : ${#ids[@]} tâche(s) réussies"
exit 0
