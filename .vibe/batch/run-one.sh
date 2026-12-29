#!/usr/bin/env bash
# run-one.sh — exécute UNE tâche dans son worktree dédié, avec gardes fail-closed.
set -uo pipefail

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/common.sh"

TASK_ID="${1:?usage: run-one.sh <task-id>}"
[[ "$TASK_ID" =~ $ID_RE ]] || die "id de tâche invalide : $TASK_ID"
[[ -n "${MISTRAL_API_KEY:-}" ]] || die "MISTRAL_API_KEY absente : lance via run-batch.sh"
[[ "$KEEP_VIBE_SESSION" =~ ^[01]$ ]] || die "KEEP_VIBE_SESSION doit valoir 0 ou 1"
JOB_FILE="$BATCH_ROOT/jobs/$TASK_ID.json"
[[ -f "$JOB_FILE" ]] || die "job introuvable: $JOB_FILE"

# Le verrou du lot reste dans l'orchestrateur, pas dans Vibe et ses descendants.
exec 9>&-

jget() { jq -r "$1" "$JOB_FILE"; }
AGENT="$(jget '.agent')"
MODEL="$(jget '.model')"
PROMPT_REL="$(jget '.prompt')"
MODE="$(jget '.mode // "readonly"')"
MAX_TURNS="$(jget '.max_turns')"
TIME_LIMIT="$(jget '.time_limit')"
MAX_PRICE="$(jget '.max_price')"
[[ "$MODE" == "readonly" || "$MODE" == "write" ]] || die "mode invalide : $MODE"
[[ "$MAX_TURNS" =~ ^[0-9]+$ && "$TIME_LIMIT" =~ ^[0-9]+$ ]] \
  || die "max_turns et time_limit doivent être des entiers"
[[ "$MAX_PRICE" =~ ^[0-9]+([.][0-9]+)?$ ]] || die "max_price invalide : $MAX_PRICE"

RUN_DIR="$BATCH_ROOT/runs/$TASK_ID"
WORKDIR="$BATCH_ROOT/worktrees/$TASK_ID"
mkdir -p "$RUN_DIR"
BASE_REF="unknown"
[[ ! -f "$RUN_DIR/base-ref.txt" ]] || BASE_REF="$(cat "$RUN_DIR/base-ref.txt")"

write_summary() {
  local rc="$1" duration="$2" guard="$3" cost="$4" tokens="$5" stop="$6" warnings="$7"
  jq -n --arg id "$TASK_ID" --arg agent "$AGENT" --arg model "$MODEL" --arg mode "$MODE" \
    --argjson rc "$rc" --argjson duration_s "$duration" \
    --arg guard "$guard" --arg cost "$cost" --arg tokens "$tokens" \
    --arg stop_reason "$stop" --arg config_warnings "$warnings" \
    --arg run_dir "$RUN_DIR" --arg workdir "$WORKDIR" --arg base_ref "$BASE_REF" \
    --argjson watchdog_s "$((TIME_LIMIT + WATCHDOG_GRACE))" \
    '{id:$id,agent:$agent,model:$model,mode:$mode,exit_code:$rc,duration_s:$duration_s,
      guard:$guard,cost_usd:$cost,total_tokens:$tokens,stop_reason:$stop_reason,
      config_warnings:$config_warnings,run_dir:$run_dir,workdir:$workdir,base_ref:$base_ref,
      watchdog_s:$watchdog_s}' > "$RUN_DIR/summary.json" \
    || die "impossible d'écrire $RUN_DIR/summary.json"
}

TEMPLATE="$KIT_DIR/$PROMPT_REL"
[[ -f "$TEMPLATE" ]] || die "gabarit introuvable: $TEMPLATE"
args=("$(cat "$TEMPLATE")" "TASK_ID" "$TASK_ID" "REPO_ROOT" "$REPO_ROOT")
while IFS=$'\t' read -r key value; do
  [[ -n "$key" ]] && args+=("$key" "$value")
done < <(jq -r '.vars // {} | to_entries[] | "\(.key)\t\(.value)"' "$JOB_FILE")
render_template "${args[@]}" > "$RUN_DIR/prompt.md"

[[ -d "$WORKDIR" ]] || die "worktree absent : $WORKDIR"
[[ -f "$BATCH_ROOT/baseline-git-status.txt" && -f "$BATCH_ROOT/baseline-git-head.txt" ]] \
  || die "baseline git absente pour $TASK_ID"

# Réservation atomique après toutes les validations susceptible de faire die,
# immédiatement avant le seul appel payant.
if ! budget_reserve "$TASK_ID" "$MAX_PRICE"; then
  write_summary 3 0 "BUDGET-EXCEEDED" "" "" "budget" "false"
  log "[$TASK_ID] skippé : budget cumulé insuffisant ($BATCH_BUDGET $)"
  exit 3
fi

log "[$TASK_ID] début agent=$AGENT model=$MODEL mode=$MODE workdir=$WORKDIR"
start="$(date +%s)"
(
  cd "$WORKDIR" || exit 97
  timeout -k "$WATCHDOG_GRACE" "$((TIME_LIMIT + WATCHDOG_GRACE))" \
    env VIBE_AUTH_MECHANISM=api_key vibe -p \
    --prompt-file "$RUN_DIR/prompt.md" \
    --agent "$AGENT" \
    --model "$MODEL" \
    --max-turns "$MAX_TURNS" \
    --time-limit "$TIME_LIMIT" \
    --max-price "$MAX_PRICE" \
    --approval-policy auto-approve \
    --trust \
    --output-dir "$RUN_DIR" \
    > "$RUN_DIR/answer.md" 2> "$RUN_DIR/stderr.log"
)
rc=$?
end="$(date +%s)"

guard="ok"
if [[ $rc -eq 124 || $rc -eq 137 ]]; then
  guard="TIMEOUT"
fi

# Le dépôt principal est surveillé en readonly COMME en write. Seules les
# modifications du worktree readonly sont interdites ; elles sont le livrable en write.
main_dirty=0
if ! git -C "$REPO_ROOT" status --porcelain > "$RUN_DIR/main-status-after.txt" 2>/dev/null; then
  main_dirty=1
fi
if ! current_head="$(git -C "$REPO_ROOT" rev-parse HEAD 2>/dev/null)"; then
  current_head="ERROR"
  main_dirty=1
fi
baseline_head="$(cat "$BATCH_ROOT/baseline-git-head.txt")"
if ! diff -q "$BATCH_ROOT/baseline-git-status.txt" "$RUN_DIR/main-status-after.txt" >/dev/null 2>&1 \
   || [[ "$current_head" != "$baseline_head" ]]; then
  main_dirty=1
fi
worktree_dirty=0
if ! git -C "$WORKDIR" status --porcelain > "$RUN_DIR/git-status-after.txt" 2>/dev/null; then
  worktree_dirty=1
fi
if [[ "$MODE" == "readonly" ]]; then
  [[ ! -s "$RUN_DIR/git-status-after.txt" ]] || worktree_dirty=1
else
  if ! git -C "$WORKDIR" diff --stat > "$RUN_DIR/diff-stat.txt" 2>/dev/null; then
    worktree_dirty=1
  fi
  printf 'worktree: %s\nbranche: agent/batch-%s\nbase: %s\n' \
    "$WORKDIR" "$TASK_ID" "$BASE_REF" > "$RUN_DIR/WORKTREE.txt"
fi
if [[ "$main_dirty" -eq 1 || "$worktree_dirty" -eq 1 ]]; then
  [[ "$guard" != "ok" ]] || guard="GIT-DIRTY"
  {
    echo "worktree $WORKDIR :"
    cat "$RUN_DIR/git-status-after.txt"
    echo "dépôt principal (baseline -> après) :"
    diff "$BATCH_ROOT/baseline-git-status.txt" "$RUN_DIR/main-status-after.txt" || true
    echo "HEAD baseline=$baseline_head après=$current_head"
  } > "$RUN_DIR/WARNING-git-dirty.txt"
  log "[$TASK_ID] GIT-DIRTY (worktree readonly ou dépôt principal)"
fi

# Guard TESTWASH (mode write uniquement) : bloque tout affaiblissement de tests ou
# tampering CI produit par l'agent (test supprimé/skippé, assertion affaiblie, policy
# modifiée) sur le diff complet du worktree vs la base, y compris fichiers non trackés.
# Binaire requis : testwash v0.21.0 (install scripts/install.sh, SHA256SUMS vérifié).
if [[ "$MODE" == "write" && "$guard" == "ok" ]]; then
  if command -v testwash >/dev/null 2>&1; then
    git -C "$WORKDIR" add -A 2>/dev/null || true
    if ! git -C "$WORKDIR" diff --cached "$BASE_REF" | testwash --fail-on error > "$RUN_DIR/testwash.log" 2>&1; then
      guard="TESTWASH"
      cp "$RUN_DIR/testwash.log" "$RUN_DIR/WARNING-testwash.txt" 2>/dev/null || true
      log "[$TASK_ID] TESTWASH : affaiblissement de tests / tampering CI détecté (voir testwash.log)"
    fi
  else
    guard="TESTWASH-MISSING"
    log "[$TASK_ID] TESTWASH-MISSING : binaire testwash requis en mode write (v0.21.0, install.sh SHA256 vérifié)"
  fi
fi

config_warnings="false"
if [[ -f "$RUN_DIR/stderr.log" ]] \
   && grep -qiE 'config issue|unknown field|unrecognized|settings in your config' "$RUN_DIR/stderr.log"; then
  config_warnings="true"
fi

cost="$(jq -r '.cost_usd // empty' "$RUN_DIR/export.json" 2>/dev/null)"
tokens="$(jq -r '.usage.total_tokens // empty' "$RUN_DIR/export.json" 2>/dev/null)"
stop_reason="$(jq -r '.stop_reason // .outcome // empty' "$RUN_DIR/export.json" 2>/dev/null)"
ledger_cost=""
if [[ -n "$cost" ]] && jq -e 'type == "number"' <<<"$cost" >/dev/null 2>&1; then
  ledger_cost="$cost"
fi
# Sans coût lisible, conserver une dépense conservative au plafond au lieu de
# libérer la réservation : les tâches parallèles ne peuvent pas sous-estimer le lot.
settle_cost="${ledger_cost:-$MAX_PRICE}"
if [[ "$guard" == "ok" ]]; then
  if [[ -z "$ledger_cost" ]]; then
    guard="COST-UNKNOWN"
  elif jq -en --argjson c "$ledger_cost" --argjson m "$MAX_PRICE" '$c > $m' >/dev/null; then
    guard="COST-OVER"
  fi
fi
if ! budget_settle "$TASK_ID" "$settle_cost"; then
  [[ "$guard" != "ok" ]] || guard="BUDGET-ERROR"
  log "[$TASK_ID] échec de comptabilisation du budget"
fi

write_summary "$rc" "$((end - start))" "$guard" "${cost:-}" "${tokens:-}" "${stop_reason:-}" "$config_warnings"

# Dernier scan des artefacts bruts après summary : binaires inclus, KEY-LEAK domine.
if [[ -n "${MISTRAL_API_KEY:-}" ]] \
   && grep -rF -f <(printf '%s' "$MISTRAL_API_KEY") "$RUN_DIR" >/dev/null 2>&1; then
  guard="KEY-LEAK"
  grep -rFl -f <(printf '%s' "$MISTRAL_API_KEY") "$RUN_DIR" \
    > "$RUN_DIR/WARNING-key-leak.txt" 2>&1
  jq '.guard = "KEY-LEAK"' "$RUN_DIR/summary.json" > "$RUN_DIR/summary.json.tmp" \
    && mv "$RUN_DIR/summary.json.tmp" "$RUN_DIR/summary.json"
  if ! redact_run_dir "$RUN_DIR"; then
    log "[$TASK_ID] ÉCHEC de la redaction KEY-LEAK"
  fi
fi
if [[ "$guard" == "KEY-LEAK" ]]; then
  log "[$TASK_ID] KEY-LEAK : artefacts redactés si résidu — révoque/régénère la clé"
fi

log "[$TASK_ID] fin rc=$rc durée=$((end - start))s guard=$guard coût=${cost:-?}$ tokens=${tokens:-?}"
final_rc=$rc
[[ $final_rc -eq 255 ]] && final_rc=254
if [[ "$guard" != "ok" && $final_rc -eq 0 ]]; then
  final_rc=1
fi
exit "$final_rc"
