#!/usr/bin/env bash
# run-batch.sh — orchestrateur fail-closed du kit batch multi-agents mirt.
set -euo pipefail

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/common.sh"

usage() {
  cat <<'EOF'
Usage : run-batch.sh [--dry-run] [--parallel N] [--only id1,id2] [--manifest F] [--no-fetch] [--max-budget N]

  --dry-run       affiche les commandes sans clé, réseau ni run
  --parallel N    runs simultanés, entier 1..32 (défaut 4)
  --only LIST     ids séparés par des virgules
  --manifest F    manifeste TOML alternatif
  --no-fetch      ne fait pas de git fetch origin
  --max-budget N  plafond cumulé en dollars (défaut : somme des max_price)

Variables : BATCH_ROOT, MISTRAL_API_ENV_FILE, MANIFEST, BATCH_BUDGET,
WATCHDOG_GRACE (défaut 60 s), KEEP_VIBE_SESSION (0/1), MISTRAL_API_BASE.
Chaque run utilise un worktree dédié. Tout guard non « ok » fait échouer le lot.
EOF
}

PARALLEL=4
DRY_RUN=0
ONLY=""
DO_FETCH=1
while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run) DRY_RUN=1; shift ;;
    --parallel) PARALLEL="${2:?--parallel attend une valeur}"; shift 2 ;;
    --only) ONLY="${2:?--only attend une liste}"; shift 2 ;;
    --manifest) MANIFEST="${2:?--manifest attend un fichier}"; shift 2 ;;
    --no-fetch) DO_FETCH=0; shift ;;
    --max-budget) BATCH_BUDGET="${2:?--max-budget attend une valeur}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) die "option inconnue: $1 (voir --help)" ;;
  esac
done

[[ "$PARALLEL" =~ ^[0-9]+$ && "$PARALLEL" -ge 1 && "$PARALLEL" -le 32 ]] \
  || die "--parallel doit être un entier 1..32"
if [[ -n "$BATCH_BUDGET" ]]; then
  [[ "$BATCH_BUDGET" =~ ^[0-9]+([.][0-9]+)?$ ]] || die "budget invalide : $BATCH_BUDGET"
fi
[[ "$WATCHDOG_GRACE" =~ ^[0-9]+$ && "$WATCHDOG_GRACE" -ge 0 ]] \
  || die "WATCHDOG_GRACE doit être un entier >= 0"
[[ "$KEEP_VIBE_SESSION" =~ ^[01]$ ]] \
  || die "KEEP_VIBE_SESSION doit valoir 0 ou 1"

need_cmd jq
need_cmd git
need_cmd realpath
[[ -x "$YQ" ]] || command -v "$YQ" >/dev/null 2>&1 || die "yq (Go) introuvable"
[[ -f "$MANIFEST" ]] || die "manifeste introuvable: $MANIFEST"

REPO_ROOT_ABS="$(cd "$REPO_ROOT" && pwd -P)"
BATCH_ROOT_ABS="$(realpath -m "$BATCH_ROOT")"
[[ "$BATCH_ROOT_ABS" != "$REPO_ROOT_ABS" \
   && "$BATCH_ROOT_ABS" != "$REPO_ROOT_ABS/"* \
   && "$REPO_ROOT_ABS" != "$BATCH_ROOT_ABS/"* ]] \
  || die "BATCH_ROOT ($BATCH_ROOT_ABS) et REPO_ROOT ($REPO_ROOT_ABS) doivent être disjoints"
REQUESTED_BATCH_ROOT="$BATCH_ROOT"

# Verrou avant la moindre écriture partagée. Le dry-run utilise une racine
# temporaire jetable : il ne prend pas flock et n'écrase jamais un lot réel.
if [[ "$DRY_RUN" == "1" ]]; then
  BATCH_ROOT="$(mktemp -d "${TMPDIR:-/tmp}/mirt-batch-dry.XXXXXX")"
  trap 'rm -rf "$BATCH_ROOT"' EXIT
else
  mkdir -p "$BATCH_ROOT"
  acquire_lock
fi
mkdir -p "$BATCH_ROOT/jobs" "$BATCH_ROOT/runs"

"$YQ" -p=toml -o=json '.' "$MANIFEST" > "$BATCH_ROOT/manifest.json" \
  || die "manifeste TOML invalide: $MANIFEST"
jq -e '.tasks | type == "array" and length > 0' "$BATCH_ROOT/manifest.json" >/dev/null \
  || die "le manifeste doit contenir un tableau [[tasks]] non vide"

jq -c '(.defaults // {}) as $d | .tasks[] | ($d + .)
       | if (.id | type) != "string" or .id == "" then error("tâche sans id")
         elif (.agent | type) != "string" or .agent == "" then error("tâche \(.id): agent manquant")
         elif (.prompt | type) != "string" or .prompt == "" then error("tâche \(.id): prompt manquant")
         elif (.model | type) != "string" or .model == "" then error("tâche \(.id): model manquant")
         elif (.max_turns | type) != "number" then error("tâche \(.id): max_turns manquant")
         elif (.time_limit | type) != "number" then error("tâche \(.id): time_limit manquant")
         elif (.max_price | type) != "number" then error("tâche \(.id): max_price manquant")
         else . end' "$BATCH_ROOT/manifest.json" > "$BATCH_ROOT/jobs/all.jsonl" \
  || die "manifeste invalide (champs requis manquants)"

# Validation avant les chemins dérivés des ids : regex, unicité, mode, outils, prix.
validate_manifest_jobs "$BATCH_ROOT/jobs/all.jsonl"

ids=()
while IFS= read -r job; do
  id="$(jq -r '.id' <<<"$job")"
  jq '.' <<<"$job" > "$BATCH_ROOT/jobs/$id.json"
  ids+=("$id")
done < "$BATCH_ROOT/jobs/all.jsonl"
log "manifeste: ${#ids[@]} tâche(s) : ${ids[*]}"

if [[ -n "$ONLY" ]]; then
  keep=()
  IFS=',' read -ra wanted <<<"$ONLY"
  for id in "${ids[@]}"; do
    for wanted_id in "${wanted[@]}"; do
      [[ "$id" == "$wanted_id" ]] && keep+=("$id") && break
    done
  done
  ids=("${keep[@]}")
  [[ ${#ids[@]} -gt 0 ]] || die "aucune tâche ne correspond à --only $ONLY"
  log "filtre --only: ${ids[*]}"
fi

: > "$BATCH_ROOT/jobs/selected.jsonl"
for id in "${ids[@]}"; do
  jq -c '.' "$BATCH_ROOT/jobs/$id.json" >> "$BATCH_ROOT/jobs/selected.jsonl"
done

if [[ "$DRY_RUN" == "1" ]]; then
  for id in "${ids[@]}"; do
    job_file="$BATCH_ROOT/jobs/$id.json"
    log "--- $id ---"
    printf 'workdir: %s (worktree dédié)\n' "$REQUESTED_BATCH_ROOT/worktrees/$id"
    printf 'VIBE_AUTH_MECHANISM=api_key vibe -p --prompt-file <rendu de %s> --agent %s --model %s --max-turns %s --time-limit %s --max-price %s --approval-policy auto-approve --trust --output-dir %s/runs/%s\n' \
      "$(jq -r '.prompt' "$job_file")" "$(jq -r '.agent' "$job_file")" "$(jq -r '.model' "$job_file")" \
      "$(jq -r '.max_turns' "$job_file")" "$(jq -r '.time_limit' "$job_file")" "$(jq -r '.max_price' "$job_file")" \
      "$REQUESTED_BATCH_ROOT" "$id"
  done
  log "dry-run terminé — aucune clé API, aucun réseau, aucun run lancé"
  exit 0
fi

# Les prérequis réels arrivent après le dry-run pour préserver le mode hors ligne.
need_cmd vibe
need_cmd timeout
need_cmd curl
need_cmd python3
need_cmd stat
need_cmd betterleaks
VIBE_HELP="$(vibe -p --help 2>&1)"
for flag in --prompt-file --max-price --max-turns --time-limit --output-dir --approval-policy --model --trust; do
  grep -q -- "$flag" <<<"$VIBE_HELP" || die "vibe ne supporte pas le flag $flag"
done
log "$(vibe --version 2>/dev/null | head -1) : flags headless requis présents"

[[ -z "$(git -C "$REPO_ROOT" status --porcelain -- .vibe/config.toml .vibe/agents)" ]] \
  || die ".vibe/config.toml et .vibe/agents/ doivent être commités pour les worktrees detach HEAD"
load_api_key
preflight_auth "$BATCH_ROOT/jobs/selected.jsonl"

if [[ "$DO_FETCH" == "1" ]]; then
  git -C "$REPO_ROOT" fetch origin --quiet || log "git fetch a échoué (refs locales conservées)"
fi

git -C "$REPO_ROOT" rev-parse HEAD > "$BATCH_ROOT/baseline-git-head.txt"
git -C "$REPO_ROOT" status --porcelain > "$BATCH_ROOT/baseline-git-status.txt"

if [[ -z "$BATCH_BUDGET" ]]; then
  BATCH_BUDGET="$(jq -s 'map(.max_price) | add // 0' "$BATCH_ROOT/jobs/selected.jsonl")"
fi
jq -en --argjson b "$BATCH_BUDGET" '$b > 0' >/dev/null || die "budget cumulé invalide : $BATCH_BUDGET"
: > "$LEDGER"

# shellcheck disable=SC2329 # fonction invoquée indirectement par le trap EXIT
cleanup_worktrees() {
  local id wt mode
  for id in "${ids[@]}"; do
    mode="$(jq -r '.mode // "readonly"' "$BATCH_ROOT/jobs/$id.json")"
    [[ "$mode" == "readonly" ]] || continue
    wt="$BATCH_ROOT/worktrees/$id"
    [[ -d "$wt" ]] || continue
    if [[ -z "$(git -C "$wt" status --porcelain 2>/dev/null)" ]]; then
      git -C "$REPO_ROOT" worktree remove "$wt" >/dev/null 2>&1 \
        || log "worktree $id conservé (suppression impossible)"
    else
      log "worktree readonly $id conservé pour forensics (modifications détectées)"
    fi
  done
  git -C "$REPO_ROOT" worktree prune >/dev/null 2>&1 || true
  return 0
}

# Pré-création séquentielle : évite les verrous git concurrents sous xargs.
trap cleanup_worktrees EXIT
mkdir -p "$BATCH_ROOT/worktrees"
# Base write = HEAD courant : la config validée est identique, y compris sur
# une branche agent déjà commitée et avancée par rapport à origin/master.
current_head="$(cat "$BATCH_ROOT/baseline-git-head.txt")"
for id in "${ids[@]}"; do
  job_file="$BATCH_ROOT/jobs/$id.json"
  mode="$(jq -r '.mode // "readonly"' "$job_file")"
  wt="$BATCH_ROOT/worktrees/$id"
  run_dir="$BATCH_ROOT/runs/$id"
  [[ ! -e "$wt" ]] || die "worktree déjà présent : $wt — utilise un BATCH_ROOT neuf"
  mkdir -p "$run_dir"
  if [[ "$mode" == "readonly" ]]; then
    printf '%s\n' "$current_head" > "$run_dir/base-ref.txt"
    git -C "$REPO_ROOT" worktree add --detach "$wt" "$current_head" > "$run_dir/git.log" 2>&1 \
      || die "échec worktree readonly $id (voir $run_dir/git.log)"
  else
    branch="agent/batch-$id"
    if git -C "$REPO_ROOT" show-ref --verify --quiet "refs/heads/$branch"; then
      die "branche write déjà existante : $branch"
    fi
    printf '%s\n' "$current_head" > "$run_dir/base-ref.txt"
    git -C "$REPO_ROOT" worktree add -b "$branch" "$wt" "$current_head" > "$run_dir/git.log" 2>&1 \
      || die "échec worktree write $id (voir $run_dir/git.log)"
  fi
done

export BATCH_ROOT REPO_ROOT KIT_DIR VIBE_CONFIG BATCH_BUDGET WATCHDOG_GRACE LEDGER KEEP_VIBE_SESSION
log "lancement de ${#ids[@]} tâche(s) (P=$PARALLEL, budget=$BATCH_BUDGET $) — BATCH_ROOT=$BATCH_ROOT"
XARGS_RC=0
printf '%s\n' "${ids[@]}" | xargs -P "$PARALLEL" -I{} bash "$KIT_DIR/run-one.sh" {} || XARGS_RC=$?
log "xargs terminé (rc=$XARGS_RC)"

# Scan indépendant des artefacts bruts, avant minimisation, y compris préflight/rapports.
# Medium évite les faux positifs LOW des métadonnées Vibe ; depth=0 évite
# l'expansion récursive des exports/session volumineux. La détection exacte de
# MISTRAL_API_KEY reste assurée séparément par run-one.sh, sans filtre.
scan_log="${BATCH_ROOT%/}-betterleaks.log"
SCAN_RC=0
betterleaks fs "$BATCH_ROOT" --no-banner --no-color --redact --exit-code=1 \
  --confidence=medium --max-decode-depth=0 > "$scan_log" 2>&1 || SCAN_RC=$?
if [[ $SCAN_RC -ne 0 ]]; then
  log "ÉCHEC betterleaks sur les artefacts (voir $scan_log)"
fi

# Ce n'est qu'après le scan des BRUTS qu'on réduit les artefacts. En cas d'alerte
# betterleaks ou KEY-LEAK, on conserve au contraire les preuves pour revue humaine.
ARTIFACT_RC=0
ARTIFACT_DEFERRED=0
for id in "${ids[@]}"; do
  run_dir="$BATCH_ROOT/runs/$id"
  summary="$run_dir/summary.json"
  if [[ $SCAN_RC -ne 0 ]] \
     || { [[ -f "$summary" ]] && jq -e '.guard == "KEY-LEAK"' "$summary" >/dev/null 2>&1; }; then
    ARTIFACT_DEFERRED=1
    log "Minimisation différée pour $id : artefacts incriminés conservés"
    continue
  fi
  if ! minimize_vibe_artifacts "$run_dir"; then
    ARTIFACT_RC=1
    log "ÉCHEC minimisation des artefacts Vibe pour $id"
    if [[ -f "$summary" ]]; then
      tmp="$summary.tmp.$$"
      if ! jq '.guard = (if .guard == "ok" then "ARTIFACT-ERROR" else .guard end)' \
           "$summary" > "$tmp" || ! mv "$tmp" "$summary"; then
        ARTIFACT_RC=1
        rm -f "$tmp" || true
      fi
    fi
  fi
done

total_cost="$(ledger_totals | jq -r '.spent')"
summary_md="$BATCH_ROOT/last-summary.md"
{
  echo "# Résumé du lot batch — $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo
  echo "| tâche | agent | modèle | mode | rc | durée (s) | coût ($) | tokens | garde |"
  echo "|---|---|---|---|---|---|---|---|---|"
  summaries=()
  for id in "${ids[@]}"; do
    summary="$BATCH_ROOT/runs/$id/summary.json"
    [[ -f "$summary" ]] || { echo "| $id | - | - | - | - | - | - | - | PAS DE RÉSUMÉ |"; continue; }
    summaries+=("$summary")
    jq -r '[.id, .agent, .model, .mode, (.exit_code|tostring), (.duration_s|tostring), (.cost_usd // "?"), (.total_tokens // "?"), .guard] | @tsv' "$summary" \
      | awk -F'\t' '{printf "| %s | %s | %s | %s | %s | %s | %s | %s | %s |\n", $1,$2,$3,$4,$5,$6,$7,$8,$9}'
  done
  echo
  if [[ ${#summaries[@]} -gt 0 ]]; then
    jq -s '"Runs documentés : \(length), succès rc=0 : \(map(select(.exit_code == 0)) | length), tokens : \((map(.total_tokens | select(. != "" and . != null) | tonumber?) | add // 0))"' "${summaries[@]}"
  else
    echo "Totaux : indisponibles (pas de summary.json)"
  fi
  echo "Coût cumulé : $total_cost $ / budget $BATCH_BUDGET $"
  echo "Scan betterleaks artefacts bruts : rc=$SCAN_RC ($scan_log)"
  echo "Minimisation artefacts Vibe : rc=$ARTIFACT_RC différée=$ARTIFACT_DEFERRED (KEEP_VIBE_SESSION=$KEEP_VIBE_SESSION)"
} > "$summary_md"
cat "$summary_md"

failures=0
for id in "${ids[@]}"; do
  summary="$BATCH_ROOT/runs/$id/summary.json"
  if [[ ! -f "$summary" ]]; then
    log "ÉCHEC: $id — pas de summary.json"
    failures=$((failures+1))
    continue
  fi
  rc="$(jq -r '.exit_code // 99' "$summary")"
  guard="$(jq -r '.guard // "?"' "$summary")"
  if [[ "$rc" != "0" || "$guard" != "ok" ]]; then
    log "ÉCHEC: $id (rc=$rc guard=$guard)"
    failures=$((failures+1))
  fi
done
if ! jq -en --argjson t "$total_cost" --argjson b "$BATCH_BUDGET" '$t <= $b' >/dev/null; then
  log "ÉCHEC : budget cumulé dépassé ($total_cost > $BATCH_BUDGET $)"
  failures=$((failures+1))
fi
if [[ $SCAN_RC -ne 0 ]]; then
  failures=$((failures+1))
fi
if [[ $ARTIFACT_RC -ne 0 ]]; then
  failures=$((failures+1))
fi
if [[ $failures -gt 0 || $XARGS_RC -ne 0 ]]; then
  log "LOT EN ÉCHEC : $failures échec(s), xargs rc=$XARGS_RC"
  exit 1
fi
log "LOT OK : ${#ids[@]} tâche(s), coût $total_cost $ / $BATCH_BUDGET $"
exit 0
