#!/usr/bin/env bash
# test-kit.sh — tests E2E du kit batch SANS API réelle (shim vibe factice).
# Couvre : chemin nominal, échec de tâche (code de sortie global non nul),
# détection de fuite de clé, dry-run sans vibe dans le PATH.
# Usage : .vibe/batch/tests/test-kit.sh   (local ou CI)
set -uo pipefail

KIT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"     # …/.vibe/batch
REPO_ROOT="$(cd "$KIT_DIR/../.." && pwd)"
PASS=0; FAIL=0
ok() { PASS=$((PASS+1)); printf 'ok   - %s\n' "$*"; }
ko() { FAIL=$((FAIL+1)); printf 'FAIL - %s\n' "$*"; }

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$TMP/bin" "$TMP/batch" "$TMP/nvbin"

# --- shim vibe factice (émule --version, -p --help, et le run avec export.json au schéma réel) ---
cat > "$TMP/bin/vibe" <<'SHIM'
#!/usr/bin/env bash
if [[ "${1:-}" == "--version" ]]; then echo "vibe 3.2.9 (shim de test)"; exit 0; fi
if [[ "${1:-}" == "-p" && "${2:-}" == "--help" ]]; then
  echo "  --prompt-file --max-price --max-turns --time-limit --output-dir --approval-policy --model --trust"
  exit 0
fi
out_dir=""; prev=""
for arg in "$@"; do
  [[ "$prev" == "--output-dir" ]] && out_dir="$arg"
  prev="$arg"
done
if [[ "${SHIM_FAIL:-0}" == "1" ]]; then echo "shim: échec volontaire" >&2; exit 1; fi
mkdir -p "$out_dir"
printf '{"cost_usd":0.01,"usage":{"input_tokens":30,"output_tokens":12,"total_tokens":42},"stop_reason":"stop","outcome":"completed","exit_code":0}\n' > "$out_dir/export.json"
if [[ "${SHIM_LEAK:-0}" == "1" ]]; then
  echo "rapport factice — fuite volontaire : ${MISTRAL_API_KEY:-<vide>}"
else
  echo "rapport factice nominal"
fi
SHIM
chmod +x "$TMP/bin/vibe"

# --- manifeste de test minimal ---
cat > "$TMP/tasks.toml" <<'TOML'
[defaults]
agent = "reviewer"
model = "mistral-large-4-0"
mode = "readonly"
max_turns = 5
time_limit = 60
max_price = 1.0

[[tasks]]
id = "t-nominal"
prompt = "prompts/review-module.md"
vars = { TARGET = "src/date.rs", FOCUS = "test E2E du kit" }
TOML

export MISTRAL_API_KEY="dummy-test-key-0123456789"
export BATCH_ROOT="$TMP/batch"
export PATH="$TMP/bin:$PATH"

run_lot() { # $1 = SHIM_FAIL, $2 = SHIM_LEAK
  ( cd "$REPO_ROOT" && SHIM_FAIL="${1:-0}" SHIM_LEAK="${2:-0}" \
      bash "$KIT_DIR/run-batch.sh" --no-fetch --manifest "$TMP/tasks.toml" ) >"$TMP/lot.log" 2>&1
  echo $?
}

# --- Test 1 : chemin nominal ---
rc=$(run_lot)
s="$BATCH_ROOT/runs/t-nominal/summary.json"
if [[ $rc -eq 0 && -f "$s" ]] \
   && [[ "$(jq -r '.guard' "$s")" == "ok" ]] \
   && [[ "$(jq -r '.exit_code' "$s")" == "0" ]] \
   && grep -q "rapport factice nominal" "$BATCH_ROOT/runs/t-nominal/answer.md" \
   && [[ "$(jq -r '.cost_usd' "$s")" == "0.01" ]]; then
  ok "chemin nominal : rc=0, guard=ok, coût et réponse capturés"
else
  ko "chemin nominal (rc=$rc)"
fi

# --- Test 2 : échec de tâche → code de sortie global non nul ---
rm -rf "$BATCH_ROOT/runs" "$BATCH_ROOT/jobs"
rc=$(run_lot 1 0)
s="$BATCH_ROOT/runs/t-nominal/summary.json"
if [[ $rc -ne 0 && -f "$s" && "$(jq -r '.exit_code' "$s")" == "1" ]]; then
  ok "échec de tâche : rc global=$rc, summary exit_code=1"
else
  ko "échec de tâche : rc global=$rc (attendu non nul)"
fi

# --- Test 3 : fuite de clé détectée ---
rm -rf "$BATCH_ROOT/runs" "$BATCH_ROOT/jobs"
rc=$(run_lot 0 1)
s="$BATCH_ROOT/runs/t-nominal/summary.json"
if [[ $rc -ne 0 && -f "$s" && "$(jq -r '.guard' "$s")" == "KEY-LEAK" && -f "$BATCH_ROOT/runs/t-nominal/WARNING-key-leak.txt" ]]; then
  ok "fuite de clé : guard=KEY-LEAK, warning écrit, rc global=$rc"
else
  ko "fuite de clé : guard=$(jq -r '.guard' "$s" 2>/dev/null) rc=$rc"
fi

# --- Test 4 : dry-run sans vibe dans le PATH ---
for t in bash jq git yq cat grep sed date mkdir rm ls head tail wc tr cut sort uname dirname basename mktemp chmod awk; do
  p=$(command -v "$t" 2>/dev/null) && ln -sf "$p" "$TMP/nvbin/$t"
done
if ( cd "$REPO_ROOT" && env -u MISTRAL_API_KEY PATH="$TMP/nvbin" \
      bash "$KIT_DIR/run-batch.sh" --dry-run --no-fetch --manifest "$TMP/tasks.toml" ) >"$TMP/dry.log" 2>&1; then
  ok "dry-run sans vibe dans le PATH"
else
  ko "dry-run sans vibe"
fi

echo
echo "Résultat : $PASS ok, $FAIL échoué(s)"
if [[ $FAIL -gt 0 ]]; then
  echo "--- dernier lot.log ---"; tail -20 "$TMP/lot.log" 2>/dev/null
  echo "--- dry.log ---"; tail -10 "$TMP/dry.log" 2>/dev/null
fi
[[ $FAIL -eq 0 ]]
