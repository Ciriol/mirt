#!/usr/bin/env bash
# test-kit.sh — tests E2E du kit batch SANS API réelle (shims vibe/curl/betterleaks).
set -uo pipefail

KIT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
REPO_ROOT="$(cd "$KIT_DIR/../.." && pwd)"
PASS=0; FAIL=0
ok() { PASS=$((PASS+1)); printf 'ok   - %s\n' "$*"; }
ko() { FAIL=$((FAIL+1)); printf 'FAIL - %s\n' "$*"; }

TMP="$(mktemp -d)"
ORIGINAL_PATH="$PATH"
BATCH_ROOT="$TMP/batch"
TEST_WRITE_BRANCH=""
mkdir -p "$TMP/bin" "$TMP/nvbin"

cleanup_worktrees() {
  local wt
  if [[ -d "$BATCH_ROOT/worktrees" ]]; then
    for wt in "$BATCH_ROOT"/worktrees/*; do
      [[ -d "$wt" ]] || continue
      git -C "$REPO_ROOT" worktree remove --force "$wt" >/dev/null 2>&1 || true
    done
  fi
  if [[ -n "$TEST_WRITE_BRANCH" ]]; then
    git -C "$REPO_ROOT" branch -D "$TEST_WRITE_BRANCH" >/dev/null 2>&1 || true
    TEST_WRITE_BRANCH=""
  fi
  git -C "$REPO_ROOT" worktree prune >/dev/null 2>&1 || true
}
cleanup_test() {
  cleanup_worktrees
  rm -f "$REPO_ROOT/.shim-main-write"
  if [[ "${KEEP_TEST_TMP:-0}" == "1" ]]; then
    printf 'Artefacts de test conservés : %s\n' "$TMP"
  else
    rm -rf "$TMP" "${BATCH_ROOT%/}-betterleaks.log"
  fi
}
trap cleanup_test EXIT

cat > "$TMP/bin/vibe" <<'SHIM'
#!/usr/bin/env bash
if [[ "${1:-}" == "--version" ]]; then echo "vibe 3.2.9 (shim)"; exit 0; fi
if [[ "${1:-}" == "-p" && "${2:-}" == "--help" ]]; then
  echo "  --prompt-file --max-price --max-turns --time-limit --output-dir --approval-policy --model --trust"
  exit 0
fi
out_dir=""; prev=""
for arg in "$@"; do
  [[ "$prev" == "--output-dir" ]] && out_dir="$arg"
  prev="$arg"
done
[[ -z "${SHIM_MARKER:-}" ]] || printf '%s\n' "$PWD" >> "$SHIM_MARKER"
[[ -z "${SHIM_SLEEP:-}" ]] || sleep "$SHIM_SLEEP"
[[ "${SHIM_WRITE:-0}" != "1" ]] || touch "$PWD/.shim-write"
[[ "${SHIM_WRITE_MAIN:-0}" != "1" ]] || touch "$REPO_ROOT/.shim-main-write"
if [[ "${SHIM_FAIL:-0}" == "1" ]]; then echo "shim: échec volontaire" >&2; exit 1; fi
mkdir -p "$out_dir/session"
printf '{"config":{"private":"journal-sensible"}}\n' > "$out_dir/session/journal.jsonl"
if [[ "${SHIM_NO_COST:-0}" == "1" ]]; then
  printf '{"config":{"private":"ne-pas-conserver"},"usage":{"total_tokens":42},"stop_reason":"stop","outcome":"completed"}\n' > "$out_dir/export.json"
else
  printf '{"config":{"private":"ne-pas-conserver"},"cost_usd":%s,"usage":{"input_tokens":30,"output_tokens":12,"total_tokens":42},"stop_reason":"stop","outcome":"completed","exit_code":0}\n' \
    "${SHIM_COST:-0.01}" > "$out_dir/export.json"
fi
if [[ "${SHIM_LEAK_BINARY:-0}" == "1" ]]; then
  printf '\0%s' "${MISTRAL_API_KEY:-}" > "$out_dir/leak.bin"
fi
if [[ "${SHIM_EXPORT_TMP_SYMLINK:-0}" == "1" ]]; then
  printf 'cible-intacte\n' > "$out_dir/tmp-target"
  ln -s 'tmp-target' "$out_dir/.export.json.minimize.tmp"
fi
if [[ "${SHIM_LEAK:-0}" == "1" ]]; then
  echo "rapport factice — fuite volontaire : ${MISTRAL_API_KEY:-<vide>}"
else
  echo "rapport factice nominal"
fi
SHIM

cat > "$TMP/bin/curl" <<'SHIM'
#!/usr/bin/env bash
[[ -z "${SHIM_CURL_MARKER:-}" ]] || printf 'called\n' > "$SHIM_CURL_MARKER"
out=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    -o) out="$2"; shift 2 ;;
    *) shift ;;
  esac
done
cat >/dev/null # configuration Authorization stdin : ne jamais la journaliser
if [[ -n "${SHIM_CURL_MODELS:-}" ]]; then
  models="$SHIM_CURL_MODELS"
else
  models='{"data":[{"id":"mistral-large-4-0"}]}'
fi
[[ -z "$out" ]] || printf '%s\n' "$models" > "$out"
printf '%s' "${SHIM_CURL_CODE:-200}"
SHIM

cat > "$TMP/bin/betterleaks" <<'SHIM'
#!/usr/bin/env bash
if [[ "${1:-}" == "--version" ]]; then echo "betterleaks 2.0.3 (shim)"; exit 0; fi
[[ -z "${SHIM_BETTERLEAKS_ARGS:-}" ]] || printf '%s\n' "$@" > "$SHIM_BETTERLEAKS_ARGS"
if [[ "${SHIM_BETTERLEAKS_RAW_CHECK:-0}" == "1" ]]; then
  [[ -f "$2/runs/t-nominal/session/journal.jsonl" ]] || exit 8
  grep -q '"config"' "$2/runs/t-nominal/export.json" || exit 9
fi
exit "${SHIM_BETTERLEAKS_RC:-0}"
SHIM

cat > "$TMP/bin/testwash" <<'SHIM'
#!/usr/bin/env bash
if [[ "${1:-}" == "--version" ]]; then echo "testwash 0.21.0 (shim)"; exit 0; fi
cat >/dev/null # vide le diff piped sur stdin
[[ -z "${SHIM_TESTWASH_ARGS:-}" ]] || printf '%s\n' "$@" > "$SHIM_TESTWASH_ARGS"
exit "${SHIM_TESTWASH_RC:-0}"
SHIM
chmod +x "$TMP/bin/vibe" "$TMP/bin/curl" "$TMP/bin/betterleaks" "$TMP/bin/testwash"

make_manifest() {
  local id="${1:-t-nominal}" mode="${2:-readonly}" agent="${3:-reviewer}"
  local model="${4:-mistral-large-4-0}" max_price="${5:-1.0}" time_limit="${6:-60}"
  cat > "$TMP/tasks.toml" <<TOML
[defaults]
agent = "$agent"
model = "$model"
mode = "$mode"
max_turns = 5
time_limit = $time_limit
max_price = $max_price

[[tasks]]
id = "$id"
prompt = "prompts/review-module.md"
vars = { TARGET = "src/date.rs", FOCUS = "test E2E du kit" }
TOML
}

reset_case() {
  cleanup_worktrees
  rm -f "$REPO_ROOT/.shim-main-write"
  rm -rf "$BATCH_ROOT" "${BATCH_ROOT%/}-betterleaks.log"
  mkdir -p "$BATCH_ROOT"
  export BATCH_ROOT
  export PATH="$TMP/bin:$ORIGINAL_PATH"
  export MISTRAL_API_KEY="dummy-test-key-0123456789"
  export SHIM_MARKER="$TMP/marker"
  export SHIM_BETTERLEAKS_ARGS="$TMP/betterleaks-args"
  export SHIM_TESTWASH_ARGS="$TMP/testwash-args"
  export SHIM_CURL_MARKER="$TMP/curl-called"
  rm -f "$SHIM_MARKER" "$SHIM_BETTERLEAKS_ARGS" "$SHIM_TESTWASH_ARGS" "$SHIM_CURL_MARKER"
  unset SHIM_FAIL SHIM_LEAK SHIM_LEAK_BINARY SHIM_EXPORT_TMP_SYMLINK SHIM_WRITE SHIM_WRITE_MAIN SHIM_SLEEP SHIM_COST SHIM_NO_COST SHIM_TESTWASH_RC
  unset SHIM_CURL_CODE SHIM_CURL_MODELS SHIM_BETTERLEAKS_RC SHIM_BETTERLEAKS_RAW_CHECK BATCH_BUDGET WATCHDOG_GRACE KEEP_VIBE_SESSION
  unset MISTRAL_API_ENV_FILE MANIFEST VIBE_CONFIG
  make_manifest
}

run_lot() {
  ( cd "$REPO_ROOT" && bash "$KIT_DIR/run-batch.sh" --no-fetch --manifest "$TMP/tasks.toml" "$@" ) \
    > "$TMP/lot.log" 2>&1
  echo $?
}

run_doctor() {
  ( cd "$REPO_ROOT" && bash "$KIT_DIR/doctor.sh" --manifest "$TMP/tasks.toml" ) \
    > "$TMP/doctor.log" 2>&1
  echo $?
}

run_doctor_with_key_file() {
  local key_file="$1"
  ( cd "$REPO_ROOT" && env -u MISTRAL_API_KEY MISTRAL_API_ENV_FILE="$key_file" \
    bash "$KIT_DIR/doctor.sh" --manifest "$TMP/tasks.toml" ) \
    > "$TMP/doctor.log" 2>&1
  echo $?
}

run_load_key() {
  local key_file="$1" expected="${2:-}"
  env -u MISTRAL_API_KEY MISTRAL_API_ENV_FILE="$key_file" KIT_DIR="$KIT_DIR" \
    EXPECTED_KEY="$expected" bash -c "
      source \"\$KIT_DIR/common.sh\"
      load_api_key
      [[ -z \"\$EXPECTED_KEY\" || \"\$MISTRAL_API_KEY\" == \"\$EXPECTED_KEY\" ]]
    "
}

field() { jq -r "$1" "$BATCH_ROOT/runs/$2/summary.json" 2>/dev/null; }

expect_reject() {
  local name="$1"; shift
  local rc
  rc="$(run_lot "$@")"
  if [[ $rc -ne 0 && ! -e "$SHIM_MARKER" ]]; then
    ok "$name"
  else
    ko "$name (rc=$rc, marker=$(test -e "$SHIM_MARKER" && echo présent || echo absent))"
  fi
}

# 1. Chemin nominal, préflight et isolation readonly.
reset_case
export SHIM_BETTERLEAKS_RAW_CHECK=1 # le scan doit voir les bruts avant minimisation
before="$(git -C "$REPO_ROOT" status --porcelain)"
rc="$(run_lot)"
after="$(git -C "$REPO_ROOT" status --porcelain)"
if [[ $rc -eq 0 && "$(field '.guard' t-nominal)" == "ok" ]] \
   && [[ "$(field '.cost_usd' t-nominal)" == "0.01" ]] \
   && grep -q "rapport factice nominal" "$BATCH_ROOT/runs/t-nominal/answer.md" \
   && grep -Fxq "$BATCH_ROOT/worktrees/t-nominal" "$SHIM_MARKER" \
   && [[ "$before" == "$after" && ! -d "$BATCH_ROOT/worktrees/t-nominal" ]] \
   && [[ "$(jq -r '.http_code' "$BATCH_ROOT/preflight-status.json")" == "200" ]] \
   && [[ "$(cat "$BATCH_ROOT/runs/t-nominal/base-ref.txt")" == "$(git -C "$REPO_ROOT" rev-parse HEAD)" ]] \
   && [[ ! -e "$BATCH_ROOT/runs/t-nominal/session" ]] \
   && jq -e 'has("config") | not' "$BATCH_ROOT/runs/t-nominal/export.json" >/dev/null; then
  ok "nominal : scan des bruts puis export minimisé, SHA, worktree dédié et cleanup"
else
  ko "nominal/isolation (rc=$rc) — voir $TMP/lot.log"
fi

# 2. Échec de tâche propagé.
reset_case
export SHIM_FAIL=1
rc="$(run_lot)"
if [[ $rc -ne 0 && "$(field '.exit_code' t-nominal)" == "1" ]]; then
  ok "échec de tâche : rc global et summary non nuls"
else
  ko "échec de tâche (rc=$rc)"
fi

# 3. Fuite de clé : guard bloquant et redaction effective.
reset_case
export SHIM_LEAK=1
rc="$(run_lot)"
if [[ $rc -ne 0 && "$(field '.guard' t-nominal)" == "KEY-LEAK" ]] \
   && grep -q '\*\*\*REDACTED\*\*\*' "$BATCH_ROOT/runs/t-nominal/answer.md" \
   && ! grep -rFq "$MISTRAL_API_KEY" "$BATCH_ROOT/runs"; then
  ok "KEY-LEAK : échec global et aucun secret résiduel dans les artefacts"
else
  ko "KEY-LEAK/redaction (rc=$rc)"
fi

# 4. Dry-run sans vibe, curl, betterleaks, flock, timeout, python ou stat.
reset_case
for tool in bash jq git yq cat grep sed date mkdir rm ls head tail wc tr cut sort uniq uname dirname basename mktemp chmod awk diff realpath; do
  path="$(command -v "$tool" 2>/dev/null)" && ln -sf "$path" "$TMP/nvbin/$tool"
done
( cd "$REPO_ROOT" && env -u MISTRAL_API_KEY PATH="$TMP/nvbin" BATCH_ROOT="$TMP/dry-batch" \
    bash "$KIT_DIR/run-batch.sh" --dry-run --no-fetch --manifest "$TMP/tasks.toml" ) \
    > "$TMP/dry.log" 2>&1
rc=$?
if [[ $rc -eq 0 ]] && grep -Fq "$TMP/dry-batch" "$TMP/dry.log" \
   && ! grep -q 'mirt-batch-dry' "$TMP/dry.log"; then
  ok "dry-run hors ligne, chemins réels affichés, sans prérequis des runs"
else
  ko "dry-run sans vibe/curl/betterleaks ou chemins temporaires affichés (rc=$rc)"
fi

# 5-10. Rejets avant tout run.
reset_case; make_manifest t-nominal read-only; expect_reject "mode invalide rejeté"
reset_case; make_manifest '../evil'; expect_reject "id avec traversal rejeté"
reset_case
make_manifest t-dup
cat >> "$TMP/tasks.toml" <<'TOML'

[[tasks]]
id = "t-dup"
prompt = "prompts/review-module.md"
TOML
expect_reject "ids dupliqués rejetés"
reset_case; expect_reject "--parallel 0 rejeté" --parallel 0
reset_case; make_manifest t-nominal readonly testgen; expect_reject "agent avec outils d'écriture refusé en readonly"
reset_case; make_manifest t-nominal readonly reviewer mistral-inexistant; expect_reject "modèle sans prix rejeté"

# 11-12. Préflight HTTP et catalogue des modèles.
reset_case
export SHIM_CURL_CODE=401
expect_reject "préflight HTTP 401 bloque avant tout run"
reset_case
export SHIM_CURL_MODELS='{"data":[]}'
expect_reject "modèle absent du catalogue préflight bloqué"

# 13. Écriture readonly : guard bloquant, attribution et isolation du dépôt principal.
reset_case
before="$(git -C "$REPO_ROOT" status --porcelain)"
export SHIM_WRITE=1
rc="$(run_lot)"
after="$(git -C "$REPO_ROOT" status --porcelain)"
if [[ $rc -ne 0 && "$(field '.guard' t-nominal)" == "GIT-DIRTY" && "$before" == "$after" ]] \
   && grep -Fxq "$BATCH_ROOT/worktrees/t-nominal" "$SHIM_MARKER"; then
  ok "GIT-DIRTY : lot bloqué dans le worktree, dépôt principal intact"
else
  ko "GIT-DIRTY/isolation (rc=$rc guard=$(field '.guard' t-nominal))"
fi

# 14-15. Coût au-dessus du plafond et coût inconnu.
reset_case
export SHIM_COST=99
rc="$(run_lot)"
if [[ $rc -ne 0 && "$(field '.guard' t-nominal)" == "COST-OVER" ]]; then
  ok "COST-OVER : dépassement du max_price bloquant"
else
  ko "COST-OVER (rc=$rc guard=$(field '.guard' t-nominal))"
fi
reset_case
export SHIM_NO_COST=1
rc="$(run_lot)"
if [[ $rc -ne 0 && "$(field '.guard' t-nominal)" == "COST-UNKNOWN" ]] \
   && jq -sc -e '((map(select(.kind=="actual")|.cost_usd)|add//0) == 1)' "$BATCH_ROOT/cost-ledger.jsonl" >/dev/null; then
  ok "COST-UNKNOWN : coût absent bloquant et dépense conservative au plafond"
else
  ko "COST-UNKNOWN (rc=$rc guard=$(field '.guard' t-nominal) ledger=$(jq -sc 'map(select(.kind=="actual")|.cost_usd)|add//0' "$BATCH_ROOT/cost-ledger.jsonl"))"
fi

# 16. Budget cumulé : seconde tâche réservée puis skippée sans appel Vibe.
reset_case
make_manifest t1
cat >> "$TMP/tasks.toml" <<'TOML'

[[tasks]]
id = "t2"
prompt = "prompts/review-module.md"
TOML
export BATCH_BUDGET=1.5
export SHIM_COST=1
rc="$(run_lot --parallel 1)"
if [[ $rc -ne 0 && "$(field '.guard' t1)" == "ok" ]] \
   && [[ "$(field '.guard' t2)" == "BUDGET-EXCEEDED" ]] \
   && [[ ! -f "$BATCH_ROOT/runs/t2/answer.md" ]] \
   && [[ "$(jq -sc 'map(select(.kind=="actual")|.cost_usd)|add//0' "$BATCH_ROOT/cost-ledger.jsonl")" == "1" ]]; then
  ok "budget cumulé : réserve atomique, skip sans run et dépense plafonnée"
else
  ko "budget cumulé (rc=$rc t1=$(field '.guard' t1) t2=$(field '.guard' t2))"
fi

# 17. Watchdog externe.
reset_case
make_manifest t-nominal readonly reviewer mistral-large-4-0 1.0 1
export WATCHDOG_GRACE=1
export SHIM_SLEEP=10
start="$(date +%s)"
rc="$(run_lot)"
elapsed=$(( $(date +%s) - start ))
if [[ $rc -ne 0 && "$(field '.guard' t-nominal)" == "TIMEOUT" && $elapsed -lt 10 ]]; then
  ok "watchdog : TIMEOUT bloquant en ${elapsed}s"
else
  ko "watchdog (rc=$rc guard=$(field '.guard' t-nominal) durée=${elapsed}s)"
fi

# 18. Verrou BATCH_ROOT : second lot refusé pendant le premier.
reset_case
(
  export SHIM_SLEEP=3
  cd "$REPO_ROOT" && bash "$KIT_DIR/run-batch.sh" --no-fetch --manifest "$TMP/tasks.toml"
) > "$TMP/lot1.log" 2>&1 &
pid=$!
for _ in $(seq 1 50); do
  [[ -s "$SHIM_MARKER" ]] && break
  sleep 0.1
done
before_jobs="$(sha256sum "$BATCH_ROOT/jobs/selected.jsonl")"
make_manifest t-foreign
(
  cd "$REPO_ROOT" && bash "$KIT_DIR/run-batch.sh" --no-fetch --manifest "$TMP/tasks.toml"
) > "$TMP/lot2.log" 2>&1
second_rc=$?
after_jobs="$(sha256sum "$BATCH_ROOT/jobs/selected.jsonl")"
wait "$pid"
first_rc=$?
if [[ $first_rc -eq 0 && $second_rc -ne 0 && "$before_jobs" == "$after_jobs" ]] \
   && grep -q "déjà en cours" "$TMP/lot2.log" \
   && [[ "$(wc -l < "$SHIM_MARKER")" -eq 1 ]]; then
  ok "verrou précoce : second lot refusé sans run ni écrasement des jobs"
else
  ko "verrou (first=$first_rc second=$second_rc)"
fi

# 19. Parseur export/espaces/guillemets et permissions strictes.
printf '  export MISTRAL_API_KEY = "unit-test-key"  \r\n' > "$TMP/key.env"
chmod 600 "$TMP/key.env"
if run_load_key "$TMP/key.env" unit-test-key > "$TMP/key-ok.log" 2>&1; then
  ok "parseur : export, espaces, guillemets et CRLF acceptés"
else
  ko "parseur export/espaces/CRLF"
fi
printf 'MISTRAL_API_KEY=unit-test-key\n' > "$TMP/key-open.env"
chmod 644 "$TMP/key-open.env"
if run_load_key "$TMP/key-open.env" > "$TMP/key-open.log" 2>&1; then
  ko "permissions 644 auraient dû être refusées"
else
  ok "permissions 644 refusées avant usage de la clé"
fi

# 20. Mode write : worktree et branche conservés pour revue humaine.
reset_case
make_manifest t-write write
TEST_WRITE_BRANCH="agent/batch-t-write"
rc="$(run_lot)"
if [[ $rc -eq 0 && -f "$BATCH_ROOT/runs/t-write/WORKTREE.txt" ]] \
   && [[ -d "$BATCH_ROOT/worktrees/t-write" ]] \
   && git -C "$REPO_ROOT" show-ref --verify --quiet refs/heads/agent/batch-t-write \
   && [[ "$(cat "$BATCH_ROOT/runs/t-write/base-ref.txt")" == "$(git -C "$REPO_ROOT" rev-parse HEAD)" ]] \
   && [[ "$(git -C "$REPO_ROOT" rev-parse refs/heads/agent/batch-t-write)" == "$(git -C "$REPO_ROOT" rev-parse HEAD)" ]]; then
  ok "mode write : branche agent/batch sur le HEAD courant, worktree conservé"
else
  ko "mode write (rc=$rc)"
fi

# 21. Le scan betterleaks des artefacts est bien bloquant.
reset_case
export SHIM_BETTERLEAKS_RC=1
rc="$(run_lot)"
if [[ $rc -ne 0 && "$(field '.guard' t-nominal)" == "ok" ]] \
   && grep -q "betterleaks" "$TMP/lot.log" \
   && grep -qx -- '--confidence=medium' "$SHIM_BETTERLEAKS_ARGS" \
   && grep -qx -- '--max-decode-depth=0' "$SHIM_BETTERLEAKS_ARGS" \
   && [[ -f "$BATCH_ROOT/runs/t-nominal/session/journal.jsonl" ]] \
   && jq -e 'has("config")' "$BATCH_ROOT/runs/t-nominal/export.json" >/dev/null; then
  ok "betterleaks : scan bloquant et artefacts incriminés conservés pour revue"
else
  ko "betterleaks bloquant (rc=$rc)"
fi

# 22. Un dry-run ne touche jamais à la racine d'un lot réel.
reset_case
mkdir -p "$BATCH_ROOT/jobs"
printf 'sentinel-jobs\n' > "$BATCH_ROOT/jobs/selected.jsonl"
printf 'sentinel-manifest\n' > "$BATCH_ROOT/manifest.json"
rc="$(run_lot --dry-run)"
if [[ $rc -eq 0 \
   && "$(cat "$BATCH_ROOT/jobs/selected.jsonl")" == "sentinel-jobs" \
   && "$(cat "$BATCH_ROOT/manifest.json")" == "sentinel-manifest" \
   && ! -e "$BATCH_ROOT/.lock" ]]; then
  ok "dry-run isolé : racine réelle et jobs inchangés, aucun verrou requis"
else
  ko "dry-run isolation (rc=$rc)"
fi

# 23. Une fuite dans un artefact binaire est détectée et redactée.
reset_case
export SHIM_LEAK_BINARY=1
rc="$(run_lot)"
if [[ $rc -ne 0 && "$(field '.guard' t-nominal)" == "KEY-LEAK" ]] \
   && grep -aFq '***REDACTED***' "$BATCH_ROOT/runs/t-nominal/leak.bin" \
   && [[ -f "$BATCH_ROOT/runs/t-nominal/session/journal.jsonl" ]] \
   && ! grep -rFq "$MISTRAL_API_KEY" "$BATCH_ROOT/runs"; then
  ok "KEY-LEAK binaire : redaction, preuves conservées, aucun secret résiduel"
else
  ko "KEY-LEAK binaire (rc=$rc guard=$(field '.guard' t-nominal))"
fi

# 24. En mode write, une modification du checkout principal reste bloquante.
reset_case
make_manifest t-write write
TEST_WRITE_BRANCH="agent/batch-t-write"
export SHIM_WRITE_MAIN=1
before="$(git -C "$REPO_ROOT" status --porcelain)"
rc="$(run_lot)"
rm -f "$REPO_ROOT/.shim-main-write"
after="$(git -C "$REPO_ROOT" status --porcelain)"
if [[ $rc -ne 0 && "$(field '.guard' t-write)" == "GIT-DIRTY" && "$before" == "$after" ]] \
   && [[ -f "$BATCH_ROOT/runs/t-write/WARNING-git-dirty.txt" ]]; then
  ok "mode write : GIT-DIRTY du dépôt principal bloquant, checkout restauré"
else
  ko "mode write dépôt principal (rc=$rc guard=$(field '.guard' t-write))"
fi

# 24b. Guard TESTWASH : en mode write, un affaiblissement de tests détecté par
# testwash (shim rc=1) fait échouer la tâche (guard=TESTWASH, rc!=0, log conservé).
reset_case
make_manifest t-write-tw write
TEST_WRITE_BRANCH="agent/batch-t-write-tw"
export SHIM_TESTWASH_RC=1
rc="$(run_lot)"
if [[ $rc -ne 0 && "$(field '.guard' t-write-tw)" == "TESTWASH" ]] \
   && [[ -f "$BATCH_ROOT/runs/t-write-tw/WARNING-testwash.txt" ]] \
   && grep -q -- '--fail-on' "$SHIM_TESTWASH_ARGS" 2>/dev/null; then
  ok "TESTWASH : affaiblissement de tests bloquant en mode write (guard=TESTWASH)"
else
  ko "TESTWASH bloquant (rc=$rc guard=$(field '.guard' t-write-tw))"
fi

# 25. La conservation brute Vibe est opt-in et explicite.
reset_case
export KEEP_VIBE_SESSION=1
rc="$(run_lot)"
if [[ $rc -eq 0 && "$(field '.guard' t-nominal)" == "ok" ]] \
   && jq -e 'has("config")' "$BATCH_ROOT/runs/t-nominal/export.json" >/dev/null \
   && [[ -f "$BATCH_ROOT/runs/t-nominal/session/journal.jsonl" ]]; then
  ok "KEEP_VIBE_SESSION=1 : config et journal bruts conservés explicitement"
else
  ko "KEEP_VIBE_SESSION (rc=$rc)"
fi

# 26. Le temporaire de minimisation ne suit aucun symlink planté.
reset_case
export SHIM_EXPORT_TMP_SYMLINK=1
rc="$(run_lot)"
if [[ $rc -ne 0 && "$(field '.guard' t-nominal)" == "ARTIFACT-ERROR" ]] \
   && [[ "$(cat "$BATCH_ROOT/runs/t-nominal/tmp-target")" == "cible-intacte" ]] \
   && [[ -L "$BATCH_ROOT/runs/t-nominal/.export.json.minimize.tmp" ]]; then
  ok "ARTIFACT-ERROR : temporaire symlink refusé sans écrire dans sa cible"
else
  ko "temporaire symlink (rc=$rc guard=$(field '.guard' t-nominal))"
fi

# 27. BATCH_ROOT et REPO_ROOT doivent être disjoints, dans les deux sens.
reset_case
saved_batch_root="$BATCH_ROOT"
inner_root="$REPO_ROOT/.batch-inside-test-$$"
if [[ -e "$inner_root" ]]; then
  ko "BATCH_ROOT disjoint : chemin de test déjà existant"
else
  export BATCH_ROOT="$inner_root"
  rc="$(run_lot)"
  export BATCH_ROOT="$saved_batch_root"
  if [[ $rc -ne 0 && ! -e "$SHIM_MARKER" && ! -e "$inner_root" ]] \
     && grep -q 'doivent être disjoints' "$TMP/lot.log"; then
    ok "BATCH_ROOT dans REPO_ROOT refusé avant toute création ou run"
  else
    ko "BATCH_ROOT disjoint (rc=$rc)"
  fi
  rm -rf "$inner_root"
fi

# 29. Doctor nominal : diagnostic hors ligne, sans Vibe run ni curl.
reset_case
rc="$(run_doctor)"
if [[ $rc -eq 0 && ! -e "$SHIM_MARKER" && ! -e "$SHIM_CURL_MARKER" ]] \
   && grep -q 'Aucun appel API effectué' "$TMP/doctor.log" \
   && ! grep -q '^FAIL -' "$TMP/doctor.log"; then
  ok "doctor nominal : prérequis validés sans appel API ni run Vibe"
else
  ko "doctor nominal (rc=$rc) — voir $TMP/doctor.log"
fi

# 30. Doctor : fichier de clé absent bloquant, toujours sans curl.
reset_case
rc="$(run_doctor_with_key_file "$TMP/absent-key.env")"
if [[ $rc -ne 0 && ! -e "$SHIM_MARKER" && ! -e "$SHIM_CURL_MARKER" ]] \
   && grep -q 'fichier de clé absent' "$TMP/doctor.log"; then
  ok "doctor : clé absente détectée sans lire de secret ni appeler l'API"
else
  ko "doctor clé absente (rc=$rc) — voir $TMP/doctor.log"
fi

# 31. Doctor : permissions de clé trop ouvertes refusées sans afficher le secret.
reset_case
doctor_key_file="$TMP/doctor-key-open.env"
doctor_dummy_secret='doctor-dummy-secret-ne-pas-afficher'
printf 'MISTRAL_API_KEY=%s\n' "$doctor_dummy_secret" > "$doctor_key_file"
chmod 644 "$doctor_key_file"
rc="$(run_doctor_with_key_file "$doctor_key_file")"
if [[ $rc -ne 0 && ! -e "$SHIM_CURL_MARKER" ]] \
   && grep -q 'attendre 600 ou 400' "$TMP/doctor.log" \
   && ! grep -Fq "$doctor_dummy_secret" "$TMP/doctor.log"; then
  ok "doctor : mode 644 refusé et contenu de la clé jamais affiché"
else
  ko "doctor permissions clé (rc=$rc) — voir $TMP/doctor.log"
fi

# 32. Doctor : Vibe absent est un échec explicite, sans appel curl.
reset_case
doctor_nvbin="$TMP/doctor-nvbin"
rm -rf "$doctor_nvbin"
mkdir -p "$doctor_nvbin"
for tool in bash jq git python3 flock timeout stat realpath grep sed awk diff xargs mktemp id yq date sort uniq cat mkdir rm dirname; do
  path="$(PATH="$ORIGINAL_PATH" command -v "$tool" 2>/dev/null)" \
    && ln -sf "$path" "$doctor_nvbin/$tool"
done
ln -sf "$TMP/bin/curl" "$doctor_nvbin/curl"
ln -sf "$TMP/bin/betterleaks" "$doctor_nvbin/betterleaks"
export PATH="$doctor_nvbin"
rc="$(run_doctor)"
export PATH="$TMP/bin:$ORIGINAL_PATH"
if [[ $rc -ne 0 && ! -e "$SHIM_MARKER" && ! -e "$SHIM_CURL_MARKER" ]] \
   && grep -q 'commande requise absente : vibe' "$TMP/doctor.log" \
   && [[ "$(grep -c '^FAIL -' "$TMP/doctor.log")" -eq 1 ]]; then
  ok "doctor : Vibe absent signalé comme unique échec, sans appel API"
else
  ko "doctor Vibe absent (rc=$rc) — voir $TMP/doctor.log"
fi

echo
echo "Résultat : $PASS ok, $FAIL échoué(s)"
if [[ $FAIL -gt 0 ]]; then
  echo "--- dernier lot.log ---"; tail -40 "$TMP/lot.log" 2>/dev/null
  echo "--- lot1.log ---"; tail -20 "$TMP/lot1.log" 2>/dev/null
  echo "--- lot2.log ---"; tail -20 "$TMP/lot2.log" 2>/dev/null
fi
[[ $FAIL -eq 0 ]]
