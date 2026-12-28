#!/usr/bin/env bash
# common.sh — fonctions partagées du kit batch multi-agents mirt.
# À sourcer (source common.sh), ne pas exécuter directement.
# Dépendances : jq, yq (Go, mikefarah), vibe, git.

KIT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$KIT_DIR/../.." && pwd)"
BATCH_ROOT="${BATCH_ROOT:-$HOME/.cache/mirt-batch}"
MANIFEST="${MANIFEST:-$KIT_DIR/tasks.toml}"
API_ENV_FILE="${MISTRAL_API_ENV_FILE:-$HOME/.secrets/mistral-api.env}"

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

# Rend un gabarit en remplaçant {{KEY}} par les valeurs.
# Usage : render_template "$contenu" KEY1 val1 KEY2 val2 ...
# Note : bash >= 5.2 (shopt patsub_replacement) interprète & et \ dans la valeur
# de remplacement — on les échappe pour une substitution littérale.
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

# Charge MISTRAL_API_KEY sans jamais l'afficher.
# Priorité : variable d'environnement déjà posée, sinon fichier dédié (JAMAIS ~/.vibe/.env,
# pour ne pas basculer les sessions interactives sur la facturation API).
load_api_key() {
  if [[ -z "${MISTRAL_API_KEY:-}" && -f "$API_ENV_FILE" ]]; then
    set -a
    # shellcheck disable=SC1090
    . "$API_ENV_FILE"
    set +a
  fi
  [[ -n "${MISTRAL_API_KEY:-}" ]] || die "MISTRAL_API_KEY absente. Crée une clé dans console.mistral.ai (La Plateforme), puis mets-la dans $API_ENV_FILE (chmod 600, format : MISTRAL_API_KEY=...) ou exporte-la. Ne la mets PAS dans ~/.vibe/.env."
  export MISTRAL_API_KEY
}
