#!/usr/bin/env bash
# run-one.sh — exécute UNE tâche du manifeste. Appelé par run-batch.sh via xargs -P.
# Usage : run-one.sh <task-id>   (variables d'env : BATCH_ROOT, REPO_ROOT, KIT_DIR, MISTRAL_API_KEY)
set -uo pipefail

source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/common.sh"

TASK_ID="${1:?usage: run-one.sh <task-id>}"
# Garde-fou : sans clé API, vibe retomberait sur l'auth OIDC et facturerait
# l'abonnement CLI. On refuse de lancer dans ce cas (passer par run-batch.sh).
[[ -n "${MISTRAL_API_KEY:-}" ]] || die "MISTRAL_API_KEY absente : lance via run-batch.sh (qui charge la clé API) pour facturer La Plateforme et non l'abonnement CLI."
JOB_FILE="$BATCH_ROOT/jobs/$TASK_ID.json"
[[ -f "$JOB_FILE" ]] || die "job introuvable: $JOB_FILE (lance d'abord run-batch.sh)"

jget() { jq -r "$1" "$JOB_FILE"; }

AGENT="$(jget '.agent')"
MODEL="$(jget '.model')"
PROMPT_REL="$(jget '.prompt')"
MODE="$(jget '.mode // "readonly"')"
MAX_TURNS="$(jget '.max_turns')"
TIME_LIMIT="$(jget '.time_limit')"
MAX_PRICE="$(jget '.max_price')"

RUN_DIR="$BATCH_ROOT/runs/$TASK_ID"
mkdir -p "$RUN_DIR"

# --- rendu du prompt (gabarit + variables built-in + vars de la tâche) ---
TEMPLATE="$KIT_DIR/$PROMPT_REL"
[[ -f "$TEMPLATE" ]] || die "gabarit introuvable: $TEMPLATE"
args=("$(cat "$TEMPLATE")" "TASK_ID" "$TASK_ID" "REPO_ROOT" "$REPO_ROOT")
while IFS=$'\t' read -r k v; do
  [[ -n "$k" ]] && args+=("$k" "$v")
done < <(jq -r '.vars // {} | to_entries[] | "\(.key)\t\(.value)"' "$JOB_FILE")
render_template "${args[@]}" > "$RUN_DIR/prompt.md"

# --- workdir selon le mode ---
if [[ "$MODE" == "write" ]]; then
  WT="$BATCH_ROOT/worktrees/$TASK_ID"
  BRANCH="agent/batch-$TASK_ID"
  if [[ ! -d "$WT" ]]; then
    mkdir -p "$BATCH_ROOT/worktrees"
    if git -C "$REPO_ROOT" rev-parse --verify --quiet "refs/heads/$BRANCH" >/dev/null; then
      git -C "$REPO_ROOT" worktree add "$WT" "$BRANCH" >"$RUN_DIR/git.log" 2>&1 \
        || die "échec git worktree add (branche existante) : voir $RUN_DIR/git.log"
    else
      git -C "$REPO_ROOT" worktree add -b "$BRANCH" "$WT" origin/master >"$RUN_DIR/git.log" 2>&1 \
        || die "échec git worktree add : voir $RUN_DIR/git.log"
    fi
  fi
  WORKDIR="$WT"
else
  WORKDIR="$REPO_ROOT"
fi

# --- run vibe headless (clé API => facturation La Plateforme, pas l'abonnement CLI) ---
log "[$TASK_ID] début agent=$AGENT model=$MODEL mode=$MODE workdir=$WORKDIR"
start=$(date +%s)
(
  cd "$WORKDIR" || exit 97
  VIBE_AUTH_MECHANISM=api_key vibe -p \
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
end=$(date +%s)

# --- gardes post-run ---
guard="ok"
if [[ "$MODE" == "readonly" ]]; then
  git -C "$REPO_ROOT" status --porcelain > "$RUN_DIR/git-status-after.txt" 2>/dev/null
  if [[ -f "$BATCH_ROOT/baseline-git-status.txt" ]] && \
     ! diff -q "$BATCH_ROOT/baseline-git-status.txt" "$RUN_DIR/git-status-after.txt" >/dev/null 2>&1; then
    guard="GIT-DIRTY"
    diff "$BATCH_ROOT/baseline-git-status.txt" "$RUN_DIR/git-status-after.txt" \
      > "$RUN_DIR/WARNING-git-dirty.txt" 2>&1
    log "[$TASK_ID] ATTENTION : working tree modifié pendant un run readonly (voir $RUN_DIR/WARNING-git-dirty.txt)"
  fi
else
  git -C "$WORKDIR" status --porcelain > "$RUN_DIR/git-status-after.txt" 2>/dev/null
  git -C "$WORKDIR" diff --stat > "$RUN_DIR/diff-stat.txt" 2>/dev/null
  printf 'worktree: %s\nbranche: %s\n' "$WORKDIR" "$BRANCH" > "$RUN_DIR/WORKTREE.txt"
fi

# --- métriques (schéma réel export.json vérifié : cost_usd, usage.total_tokens) ---
cost="$(jq -r '.cost_usd // empty' "$RUN_DIR/export.json" 2>/dev/null)"
tokens="$(jq -r '.usage.total_tokens // empty' "$RUN_DIR/export.json" 2>/dev/null)"
stop_reason="$(jq -r '.stop_reason // .outcome // empty' "$RUN_DIR/export.json" 2>/dev/null)"

jq -n --arg id "$TASK_ID" --arg agent "$AGENT" --arg model "$MODEL" --arg mode "$MODE" \
  --argjson rc "$rc" --argjson duration_s "$((end - start))" \
  --arg guard "$guard" --arg cost "${cost:-}" --arg tokens "${tokens:-}" \
  --arg stop_reason "${stop_reason:-}" \
  --arg run_dir "$RUN_DIR" \
  '{id:$id, agent:$agent, model:$model, mode:$mode, exit_code:$rc, duration_s:$duration_s, guard:$guard, cost_usd:$cost, total_tokens:$tokens, stop_reason:$stop_reason, run_dir:$run_dir}' \
  > "$RUN_DIR/summary.json"

log "[$TASK_ID] fin rc=$rc durée=$((end - start))s guard=$guard coût=${cost:-?}$ tokens=${tokens:-?}"
exit 0 # une tâche en échec ne doit pas faire échouer tout le lot xargs
