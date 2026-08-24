#!/usr/bin/env bash
# Arma una build de verdad del Explorador: revisa tipos (rápido, para
# cortar temprano si algo no compila) y después la build completa
# (bundles .deb + AppImage vía tauri.conf.json, más el binario suelto en
# src-tauri/target/release/explorador).
#
# Uso:
#   ./build.sh            build completa con bundles
#   ./build.sh --no-bundle   solo el binario release, sin empaquetar (más rápido)
set -euo pipefail
cd "$(dirname "$0")"

echo "== Tipos del frontend (tsc) =="
npx tsc --noEmit

echo "== Tipos de Rust (cargo check) =="
(cd src-tauri && cargo check)

echo "== Build =="
if [[ "${1:-}" == "--no-bundle" ]]; then
  npm run tauri build -- --no-bundle
else
  npm run tauri build
fi

echo
echo "Listo."
echo "  Binario:  src-tauri/target/release/explorador"
if [[ "${1:-}" != "--no-bundle" ]]; then
  echo "  Bundles:  src-tauri/target/release/bundle/"
fi
