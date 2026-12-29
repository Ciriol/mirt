#!/usr/bin/env bash
# doctor.sh — diagnostic local du kit batch, SANS appel API et SANS lire le secret.
set -uo pipefail

# shellcheck source=/dev/null
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/common.sh"

PASS=0
WARN=0
FAIL=0
ok() { PASS=$((PASS+1)); printf 'OK   - %s\n' "$*"; }
warn() { WARN=$((WARN+1)); printf 'WARN - %s\n' "$*"; }
fail() { FAIL=$((FAIL+1)); printf 'FAIL - %s\n' "$*"; }
have() { command -v "$1" >/dev/null 2>&1; }

usage() {
  cat <<'EOF'
Usage : doctor.sh [--manifest F]

Vérifie les prérequis locaux du kit batch sans appel API et sans lire le
contenu de la clé. Le dry-run du manifeste utilise une racine temporaire.

Options :
  --manifest F  manifeste TOML alternatif (chemin relatif au dépôt accepté)
  -h, --help    afficher cette aide

Variables : BATCH_ROOT, MISTRAL_API_ENV_FILE, MANIFEST, VIBE_CONFIG.
Codes de sortie : 0 si aucun échec (avertissements possibles), 1 sinon.
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --manifest)
      [[ $# -ge 2 ]] || { printf 'FAIL - --manifest attend un fichier\n'; exit 1; }
      MANIFEST="$2"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      printf 'FAIL - option inconnue : %s\n' "$1"
      exit 1
      ;;
  esac
done
[[ "$MANIFEST" == /* ]] || MANIFEST="$REPO_ROOT/$MANIFEST"

if ! have mktemp; then
  printf 'FAIL - commande mktemp absente, diagnostic impossible\n'
  exit 1
fi
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

check_commands() {
  local cmd version help flag missing
  ok "bash $BASH_VERSION (>= 5.2 requis)"
  for cmd in jq git curl python3 flock timeout stat realpath betterleaks vibe \
    grep sed awk diff xargs mktemp id; do
    if have "$cmd"; then
      ok "commande '$cmd' présente"
    else
      fail "commande requise absente : $cmd"
    fi
  done
  if [[ -x "$YQ" ]] || have "$YQ"; then
    ok "yq accessible : $YQ"
  else
    fail "yq (Go) introuvable"
  fi
  for cmd in prek shellcheck; do
    if have "$cmd"; then
      ok "commande optionnelle '$cmd' présente"
    else
      warn "commande optionnelle absente : $cmd (hooks/CI, pas requis pour un run)"
    fi
  done

  if have stat && stat -c '%a' "$REPO_ROOT" >/dev/null 2>&1; then
    ok "stat GNU fonctionnel"
  else
    fail "stat GNU (-c) absent ou non fonctionnel"
  fi
  if have realpath && realpath -m "$BATCH_ROOT" >/dev/null 2>&1; then
    ok "realpath GNU fonctionnel"
  else
    fail "realpath GNU (-m) absent ou non fonctionnel"
  fi

  if have vibe; then
    if version="$(vibe --version 2>&1)"; then
      ok "Vibe détecté : ${version%%$'\n'*}"
    else
      fail "échec de 'vibe --version'"
    fi
    if help="$(vibe -p --help 2>&1)"; then
      missing=0
      for flag in --prompt-file --max-price --max-turns --time-limit \
        --output-dir --approval-policy --model --trust; do
        if ! grep -q -- "$flag" <<<"$help"; then
          fail "flag Vibe requis absent : $flag"
          missing=1
        fi
      done
      [[ "$missing" -eq 1 ]] || ok "flags headless Vibe requis présents"
    else
      fail "échec de 'vibe -p --help'"
    fi
  fi

  if have betterleaks; then
    if version="$(betterleaks --version 2>&1)"; then
      ok "betterleaks détecté : ${version%%$'\n'*}"
    else
      fail "échec de 'betterleaks --version'"
    fi
  fi

  if have testwash; then
    if version="$(testwash --version 2>&1)"; then
      ok "testwash détecté : ${version%%$'\n'*} (guard TESTWASH actif en mode write)"
    else
      fail "échec de 'testwash --version'"
    fi
  else
    warn "testwash absent du PATH : REQUIS pour tout run batch en mode write (guard TESTWASH fail-closed) — installer v0.21.0 via scripts/install.sh (SHA256SUMS vérifié) ou cargo binstall testwash"
  fi
}

check_repo() {
  local head dirty
  if ! have git || ! git -C "$REPO_ROOT" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    fail "REPO_ROOT n'est pas un worktree Git : $REPO_ROOT"
    return
  fi
  ok "worktree Git détecté : $REPO_ROOT"
  if head="$(git -C "$REPO_ROOT" rev-parse HEAD 2>/dev/null)"; then
    ok "HEAD : $head"
  else
    fail "impossible de résoudre HEAD"
  fi
  if dirty="$(git -C "$REPO_ROOT" status --porcelain -- .vibe/config.toml .vibe/agents 2>/dev/null)"; then
    if [[ -z "$dirty" ]]; then
      ok ".vibe/config.toml et .vibe/agents/ sont commités et propres"
    else
      fail ".vibe/config.toml ou .vibe/agents/ ont des changements non commités"
      printf '%s\n' "$dirty" | sed 's/^/  | /'
    fi
  else
    fail "impossible de lire le statut Git de .vibe/config.toml et .vibe/agents/"
  fi
}

check_paths() {
  local repo_abs batch_abs
  if ! have realpath; then
    warn "contrôle des chemins ignoré : realpath absent"
    return
  fi
  repo_abs="$(cd "$REPO_ROOT" && pwd -P)"
  batch_abs="$(realpath -m "$BATCH_ROOT")"
  if [[ "$batch_abs" != "$repo_abs" \
    && "$batch_abs" != "$repo_abs/"* \
    && "$repo_abs" != "$batch_abs/"* ]]; then
    ok "BATCH_ROOT disjoint de REPO_ROOT : $batch_abs"
  else
    fail "BATCH_ROOT ($batch_abs) et REPO_ROOT ($repo_abs) doivent être disjoints"
  fi
}

check_key() {
  local perms owner expected_owner
  # Volontairement aucun cat, grep, source ou parser sur le fichier de clé.
  if [[ -n "${MISTRAL_API_KEY:-}" ]]; then
    ok "MISTRAL_API_KEY est présente dans l'environnement (valeur non affichée)"
    return
  fi
  if [[ ! -e "$API_ENV_FILE" ]]; then
    fail "fichier de clé absent : $API_ENV_FILE (ou exporter MISTRAL_API_KEY)"
    return
  fi
  if [[ ! -f "$API_ENV_FILE" || ! -s "$API_ENV_FILE" ]]; then
    fail "fichier de clé non régulier ou vide : $API_ENV_FILE"
    return
  fi
  if ! have stat || ! have id; then
    fail "stat/id requis pour contrôler les permissions de $API_ENV_FILE"
    return
  fi
  perms="$(stat -c '%a' "$API_ENV_FILE" 2>/dev/null)"
  owner="$(stat -c '%U' "$API_ENV_FILE" 2>/dev/null)"
  expected_owner="$(id -un)"
  if [[ ( "$perms" == "600" || "$perms" == "400" ) && "$owner" == "$expected_owner" ]]; then
    ok "fichier de clé présent : mode $perms, propriétaire $owner (contenu non lu)"
  else
    fail "clé $API_ENV_FILE : mode $perms/propriétaire $owner ; attendre 600 ou 400 et $expected_owner"
  fi
}

check_manifest() {
  local missing=0 cmd
  for cmd in bash jq git realpath grep sed awk diff mktemp; do
    if ! have "$cmd"; then
      missing=1
    fi
  done
  if [[ ! -x "$YQ" ]] && ! have "$YQ"; then
    missing=1
  fi
  if [[ "$missing" -eq 1 ]]; then
    warn "dry-run du manifeste ignoré : prérequis manquants"
    return
  fi
  if [[ ! -f "$MANIFEST" ]]; then
    fail "manifeste introuvable : $MANIFEST"
    return
  fi
  if ( cd "$REPO_ROOT" && bash "$KIT_DIR/run-batch.sh" --dry-run --no-fetch --manifest "$MANIFEST" ) \
    >"$TMP/dry-run.log" 2>&1; then
    ok "manifeste, profils et prix validés par le dry-run hors ligne"
  else
    fail "dry-run du manifeste en échec : $MANIFEST"
    sed 's/^/  | /' "$TMP/dry-run.log"
  fi
}

check_commands
check_repo
check_paths
check_key
check_manifest

printf '\nRésultat : %d ok, %d avertissement(s), %d échec(s)\n' "$PASS" "$WARN" "$FAIL"
printf 'Aucun appel API effectué. Contenu de la clé non lu ; validité distante non testée.\n'
printf 'Pour tester la clé et les modèles distants, faire ensuite un smoke réel payant.\n'
[[ "$FAIL" -eq 0 ]]
