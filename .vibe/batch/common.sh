#!/usr/bin/env bash
# common.sh — fonctions partagées du kit batch multi-agents mirt.
# À sourcer (source common.sh), ne pas exécuter directement.
# shellcheck disable=SC2034 # variables utilisées par les scripts qui sourcent ce fichier

KIT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="${REPO_ROOT:-$(cd "$KIT_DIR/../.." && pwd)}"
BATCH_ROOT="${BATCH_ROOT:-$HOME/.cache/mirt-batch}"
MANIFEST="${MANIFEST:-$KIT_DIR/tasks.toml}"
API_ENV_FILE="${MISTRAL_API_ENV_FILE:-$HOME/.secrets/mistral-api.env}"
VIBE_CONFIG="${VIBE_CONFIG:-$REPO_ROOT/.vibe/config.toml}"
BATCH_BUDGET="${BATCH_BUDGET:-}"
WATCHDOG_GRACE="${WATCHDOG_GRACE:-60}"
KEEP_VIBE_SESSION="${KEEP_VIBE_SESSION:-0}"
LEDGER="$BATCH_ROOT/cost-ledger.jsonl"
ID_RE='^[a-z0-9][a-z0-9-]{0,63}$'

# yq Go peut ne pas être dans le PATH des scripts : repli sur l'installation utilisateur.
if command -v yq >/dev/null 2>&1; then
  YQ="$(command -v yq)"
elif [[ -x "$HOME/.local/bin/yq" ]]; then
  YQ="$HOME/.local/bin/yq"
else
  YQ="yq"
fi

log() { printf '[%s] %s\n' "$(date +%H:%M:%S)" "$*" >&2; }
die() { log "ERREUR: $*"; exit 1; }
need_cmd() { command -v "$1" >/dev/null 2>&1 || die "commande requise absente: $1 (installe-la ou ajuste le PATH)"; }

# Le remplacement des gabarits échappe & et \ pour patsub_replacement (bash 5.2+).
(( BASH_VERSINFO[0] > 5 || (BASH_VERSINFO[0] == 5 && BASH_VERSINFO[1] >= 2) )) \
  || die "bash >= 5.2 requis (version courante : $BASH_VERSION)"
shopt -s patsub_replacement

render_template() {
  local content="$1"; shift
  while [[ $# -ge 2 ]]; do
    local key="$1" value="$2"; shift 2
    value="${value//\\/\\\\}"
    value="${value//&/\\&}"
    content="${content//\{\{$key\}\}/$value}"
  done
  printf '%s' "$content"
}

acquire_lock() {
  need_cmd flock
  exec 9>"$BATCH_ROOT/.lock" || die "impossible d'ouvrir $BATCH_ROOT/.lock"
  flock -n 9 || die "un lot batch est déjà en cours sur $BATCH_ROOT"
}

# Valide les jobs JSONL avant toute création de chemin ou tout run.
validate_manifest_jobs() {
  local jobs="$1" job id agent mode model prompt agent_file dups
  dups="$(jq -r '.id' "$jobs" | sort | uniq -d)"
  [[ -z "$dups" ]] || die "ids de tâches dupliqués : $dups"
  while IFS= read -r job; do
    id="$(jq -r '.id' <<<"$job")"
    agent="$(jq -r '.agent' <<<"$job")"
    mode="$(jq -r '.mode // "readonly"' <<<"$job")"
    model="$(jq -r '.model' <<<"$job")"
    prompt="$(jq -r '.prompt' <<<"$job")"
    [[ "$id" =~ $ID_RE ]] || die "id invalide '$id' (attendu : $ID_RE)"
    [[ "$agent" =~ $ID_RE ]] || die "tâche $id : nom d'agent invalide '$agent'"
    [[ "$mode" == "readonly" || "$mode" == "write" ]] \
      || die "tâche $id : mode '$mode' invalide (readonly|write)"
    [[ "$model" =~ ^[a-zA-Z0-9._-]+$ ]] || die "tâche $id : modèle invalide '$model'"
    [[ "$prompt" != /* ]] || die "tâche $id : prompt absolu interdit"
    case "/$prompt/" in
      *"/../"*|*"/./"*) die "tâche $id : traversal interdit dans prompt '$prompt'" ;;
    esac
    [[ -f "$KIT_DIR/$prompt" ]] || die "tâche $id : gabarit introuvable '$prompt'"
    jq -e '(.max_price | type == "number" and . > 0)
           and (.max_turns | type == "number" and . > 0 and (floor == .))
           and (.time_limit | type == "number" and . > 0 and (floor == .))' <<<"$job" >/dev/null \
      || die "tâche $id : max_price > 0 et max_turns/time_limit entiers > 0 requis"
    agent_file="$REPO_ROOT/.vibe/agents/$agent.toml"
    [[ -f "$agent_file" ]] || die "tâche $id : agent inconnu '$agent'"
    if [[ "$mode" == "readonly" ]]; then
      "$YQ" -p=toml -o=json '.enabled_tools // []' "$agent_file" \
        | jq -e 'all(.[]; . != "write_file" and . != "edit")' >/dev/null \
        || die "tâche $id : agent '$agent' avec outils d'écriture interdit en readonly"
    fi
    [[ -f "$VIBE_CONFIG" ]] || die "config Vibe introuvable : $VIBE_CONFIG"
    "$YQ" -p=toml -o=json '.models // []' "$VIBE_CONFIG" \
      | jq -e --arg m "$model" 'any(.[]; .name == $m and (.input_price // 0) > 0 and (.output_price // 0) > 0)' >/dev/null \
      || die "tâche $id : modèle '$model' absent ou sans prix dans $VIBE_CONFIG"
  done < "$jobs"
}

# Extrait la clé sans jamais la sourcer. Accepte KEY=value, export KEY=value,
# les espaces autour de '=', les guillemets et le token nu sans '='.
_parse_key_lines() {
  local line key=""
  while IFS= read -r line || [[ -n "$line" ]]; do
    line="${line%$'\r'}"
    line="$(sed -E 's/^[[:space:]]+//; s/[[:space:]]+$//; s/^(export[[:space:]]+)?MISTRAL_API_KEY[[:space:]]*=[[:space:]]*/MISTRAL_API_KEY=/' <<<"$line")"
    case "$line" in
      ''|'#'*|sops_*|ENC\[*) continue ;;
      MISTRAL_API_KEY=*) key="${line#MISTRAL_API_KEY=}"; break ;;
      *=*) continue ;;
      *) [[ -z "$key" ]] && key="$line" ;;
    esac
  done
  key="${key%\"}"; key="${key#\"}"; key="${key%\'}"; key="${key#\'}"
  if [[ -n "$key" ]]; then
    [[ "$key" =~ [[:space:]] ]] && die "clé API invalide : espaces dans $API_ENV_FILE"
    MISTRAL_API_KEY="$key"
  fi
}

check_key_file_perms() {
  need_cmd stat
  local perms owner
  perms="$(stat -c '%a' "$API_ENV_FILE")"
  owner="$(stat -c '%U' "$API_ENV_FILE")"
  [[ "$perms" == "600" || "$perms" == "400" ]] \
    || die "permissions $perms sur $API_ENV_FILE — chmod 600 (ou 400) requis"
  [[ "$owner" == "$(id -un)" ]] \
    || die "$API_ENV_FILE n'appartient pas à $(id -un)"
}

load_api_key() {
  if [[ -z "${MISTRAL_API_KEY:-}" && -f "$API_ENV_FILE" ]]; then
    check_key_file_perms
    if grep -qE '^[[:space:]]*sops_' "$API_ENV_FILE" 2>/dev/null \
       || grep -qE '=[[:space:]]*ENC\[|^[[:space:]]*ENC\[' "$API_ENV_FILE" 2>/dev/null; then
      need_cmd sops
      local plain
      plain="$(sops -d --input-type env --output-type env "$API_ENV_FILE" 2>/dev/null)" \
        || die "échec du déchiffrement sops de $API_ENV_FILE"
      _parse_key_lines <<<"$plain"
    else
      _parse_key_lines < "$API_ENV_FILE"
    fi
  fi
  [[ -n "${MISTRAL_API_KEY:-}" ]] \
    || die "MISTRAL_API_KEY absente ou format invalide dans $API_ENV_FILE (KEY=value, export KEY=value ou token nu)"
  export MISTRAL_API_KEY
}

# Préflight gratuit : la clé passe par stdin à curl, jamais par argv ou un fichier.
preflight_auth() {
  need_cmd curl
  local jobs="${1:-$BATCH_ROOT/jobs/selected.jsonl}" code model
  code="$(printf 'header = "Authorization: Bearer %s"\n' "$MISTRAL_API_KEY" \
    | curl -sS --max-time 15 -o "$BATCH_ROOT/preflight-models.json" -w '%{http_code}' -K - \
      "${MISTRAL_API_BASE:-https://api.mistral.ai}/v1/models")" \
    || die "préflight auth : curl en échec — aucun run lancé"
  [[ "$code" == "200" ]] \
    || die "préflight auth : HTTP $code sur /v1/models — aucun run lancé"
  jq -e '.data | type == "array"' "$BATCH_ROOT/preflight-models.json" >/dev/null \
    || die "préflight auth : réponse /v1/models invalide"
  while IFS= read -r model; do
    jq -e --arg m "$model" 'any(.data[]?; .id == $m)' "$BATCH_ROOT/preflight-models.json" >/dev/null \
      || die "préflight auth : modèle '$model' non servi par cette clé"
  done < <(jq -r '.model' "$jobs" | sort -u)
  jq -n --argjson code "$code" '{preflight:"ok",http_code:$code}' \
    > "$BATCH_ROOT/preflight-status.json"
  log "préflight auth OK (HTTP 200, modèles requis visibles)"
}

ledger_totals() {
  if [[ -f "$LEDGER" ]]; then
    jq -sc '{spent:(map(select(.kind=="actual")|.cost_usd)|add//0), reserved:(map(select(.kind=="reserve")|.cost_usd)|add//0)}' "$LEDGER"
  else
    printf '{"spent":0,"reserved":0}\n'
  fi
}

budget_reserve() {
  local id="$1" max_price="$2" totals
  (
    flock -x 8 || exit 1
    totals="$(ledger_totals)"
    jq -en --argjson t "$totals" --argjson m "$max_price" --argjson b "$BATCH_BUDGET" \
      '$t.spent + $t.reserved + $m <= $b' >/dev/null || exit 1
    jq -cn --arg id "$id" --argjson c "$max_price" '{id:$id,kind:"reserve",cost_usd:$c}' >> "$LEDGER" || exit 1
  ) 8>"$BATCH_ROOT/.ledger.lock"
}

budget_settle() {
  local id="$1" cost="${2:-}" tmp="$LEDGER.tmp.$$"
  (
    flock -x 8 || exit 1
    if [[ -f "$LEDGER" ]]; then
      jq -c --arg id "$id" 'select(.id != $id)' "$LEDGER" > "$tmp" || exit 1
    else
      : > "$tmp"
    fi
    if [[ -n "$cost" ]]; then
      jq -cn --arg id "$id" --argjson c "$cost" '{id:$id,kind:"actual",cost_usd:$c}' >> "$tmp" || exit 1
    fi
    mv "$tmp" "$LEDGER" || exit 1
  ) 8>"$BATCH_ROOT/.ledger.lock"
}

# Remplace la clé par ***REDACTED*** dans tous les artefacts, sans suivre les symlinks.
redact_run_dir() {
  local dir="$1"
  [[ -n "${MISTRAL_API_KEY:-}" ]] || return 0
  need_cmd python3
  python3 - "$dir" <<'PY'
import os
import sys

key = os.environ.get("MISTRAL_API_KEY", "").encode()
if not key:
    raise SystemExit(0)
for root, dirs, files in os.walk(sys.argv[1], followlinks=False):
    dirs[:] = [d for d in dirs if not os.path.islink(os.path.join(root, d))]
    for name in files:
        path = os.path.join(root, name)
        if os.path.islink(path):
            continue
        with open(path, "rb") as handle:
            data = handle.read()
        if key in data:
            with open(path, "wb") as handle:
                handle.write(data.replace(key, b"***REDACTED***"))
PY
}

# Vibe --output-dir copie la config effective et le journal dans export.json/session/.
# Par défaut, ne conserver que les métriques utiles au batch ; KEEP_VIBE_SESSION=1
# garde les artefacts bruts, potentiellement sensibles, pour forensics explicite.
minimize_vibe_artifacts() {
  local dir="$1"
  [[ "${KEEP_VIBE_SESSION:-0}" == "1" ]] && return 0
  need_cmd python3
  python3 - "$dir" <<'PY'
import json
import os
from pathlib import Path
import shutil
import sys

run_dir = Path(sys.argv[1])
export = run_dir / "export.json"
keep = (
    "schema_version", "vibe_version", "session_id", "started_at", "ended_at",
    "exit_code", "outcome", "stop_reason", "cost_usd", "usage", "warnings", "error",
)
if export.is_symlink():
    raise SystemExit("export.json ne doit pas être un symlink")
if export.exists():
    with export.open("r", encoding="utf-8") as handle:
        data = json.load(handle)
    if not isinstance(data, dict):
        raise SystemExit("export.json racine non objet")
    minimal = {key: data[key] for key in keep if key in data}
    temporary = run_dir / ".export.json.minimize.tmp"
    flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | getattr(os, "O_NOFOLLOW", 0)
    descriptor = os.open(temporary, flags, 0o600)
    with os.fdopen(descriptor, "w", encoding="utf-8") as handle:
        json.dump(minimal, handle, ensure_ascii=False, separators=(",", ":"))
        handle.write("\n")
    os.replace(temporary, export)
session = run_dir / "session"
if session.is_symlink():
    session.unlink()
elif session.exists():
    shutil.rmtree(session)
PY
}
