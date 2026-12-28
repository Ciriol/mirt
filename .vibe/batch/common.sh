#!/usr/bin/env bash
# common.sh — fonctions partagées du kit batch multi-agents mirt.
# À sourcer (source common.sh), ne pas exécuter directement.
# Dépendances : jq, yq (Go, mikefarah), vibe, git.
# shellcheck disable=SC2034 # variables utilisées par les scripts qui sourcent ce fichier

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

# Extrait MISTRAL_API_KEY de lignes lues sur stdin (format KEY=value, guillemets
# tolérés, ou token nu sur la 1re ligne non vide / non commentaire). Ignore les
# métadonnées sops (sops_*) et les valeurs encore chiffrées (ENC[...]).
# Pose MISTRAL_API_KEY en global (exporté par load_api_key).
_parse_key_lines() {
  local line key=""
  while IFS= read -r line || [[ -n "$line" ]]; do
    line="${line%$'\r'}"
    case "$line" in
      ''|'#'*|sops_*|ENC\[*) continue ;;
      MISTRAL_API_KEY=*) key="${line#MISTRAL_API_KEY=}"; break ;;
      *) [[ -z "$key" ]] && key="$line" ;;
    esac
  done
  key="${key%\"}"; key="${key#\"}"; key="${key%\'}"; key="${key#\'}"
  [[ -n "$key" ]] && MISTRAL_API_KEY="$key"
}

# Charge MISTRAL_API_KEY sans jamais l'afficher NI écrire le plaintext sur disque.
# Formats acceptés dans $API_ENV_FILE :
#   MISTRAL_API_KEY=<clé>   (guillemets simples/doubles tolérés autour de la valeur)
#   <clé>                   (token nu sur la première ligne non vide / non commentaire)
#   fichier chiffré sops (format env) — déchiffré à la volée via `sops -d`
#   (clé age via SOPS_AGE_KEY_FILE ou trousseau) ; le plaintext reste en variable.
# Priorité : variable d'environnement déjà posée, sinon le fichier (parsé ligne à
# ligne — jamais sourcé, un source exécute le contenu et peut leak la clé dans
# les messages d'erreur). JAMAIS ~/.vibe/.env : cela basculerait les sessions
# interactives sur la facturation API.
load_api_key() {
  if [[ -z "${MISTRAL_API_KEY:-}" && -f "$API_ENV_FILE" ]]; then
    if grep -qE 'ENC\[|^sops_' "$API_ENV_FILE" 2>/dev/null; then
      need_cmd sops
      local plain
      plain="$(sops -d --input-type env --output-type env "$API_ENV_FILE" 2>/dev/null)" \
        || die "échec du déchiffrement sops de $API_ENV_FILE — clé age disponible ? (SOPS_AGE_KEY_FILE ou trousseau ; sops --version)"
      _parse_key_lines <<<"$plain"
    else
      _parse_key_lines < "$API_ENV_FILE"
    fi
  fi
  [[ -n "${MISTRAL_API_KEY:-}" ]] || die "MISTRAL_API_KEY absente. Formats acceptés dans $API_ENV_FILE : MISTRAL_API_KEY=<clé>, <clé> (token nu, 1re ligne), ou fichier chiffré sops (env). Ne mets pas ce fichier dans ~/.vibe/.env et ne le source jamais."
  export MISTRAL_API_KEY
}
