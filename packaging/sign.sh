#!/usr/bin/env bash
# Firma un archivo con la clave de actualizaciones (formato Tauri) y deja `<archivo>.sig` al lado.
#   packaging/sign.sh ARCHIVO CLAVE
# Usa, en este orden: `tauri signer sign` (tauri o cargo-tauri en el PATH), `npx @tauri-apps/cli`,
# `minisign`, `rsign`. La contraseña de la clave, si tiene, va en TAURI_SIGNING_PRIVATE_KEY_PASSWORD.
# La clave se pasa por ruta y no se copia ni se muestra.
set -euo pipefail
FILE="$1"; KEY="$2"
[ -f "$FILE" ] && [ -f "$KEY" ] || { echo "sign.sh: falta el archivo o la clave" >&2; exit 1; }
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}"
rm -f "$FILE.sig"
if command -v tauri >/dev/null; then
  tauri signer sign -f "$KEY" "$FILE" >/dev/null
elif command -v cargo-tauri >/dev/null; then
  cargo tauri signer sign -f "$KEY" "$FILE" >/dev/null
elif command -v npx >/dev/null && [ -n "${WAYPOINT_USE_NPX_TAURI:-}" ]; then
  npx --yes @tauri-apps/cli@2 signer sign -f "$KEY" "$FILE" >/dev/null
elif command -v minisign >/dev/null || command -v rsign >/dev/null; then
  TMPK=$(mktemp); trap 'rm -f "$TMPK" "$FILE.minisig"' EXIT
  ( umask 077; base64 -d < "$KEY" > "$TMPK" )
  if command -v minisign >/dev/null; then
    printf '%s\n' "$TAURI_SIGNING_PRIVATE_KEY_PASSWORD" | minisign -S -s "$TMPK" -m "$FILE" -x "$FILE.minisig" >/dev/null
  else
    printf '%s\n' "$TAURI_SIGNING_PRIVATE_KEY_PASSWORD" | rsign sign -s "$TMPK" -x "$FILE.minisig" "$FILE" >/dev/null
  fi
  base64 -w0 < "$FILE.minisig" > "$FILE.sig"
else
  echo "sign.sh: no hay con que firmar. Instala la CLI de Tauri (cargo install tauri-cli) o minisign." >&2
  exit 1
fi
[ -s "$FILE.sig" ] || { echo "sign.sh: no se generó la firma" >&2; exit 1; }
