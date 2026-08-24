#!/usr/bin/env bash
# Arma una build de verdad del Explorador: revisa tipos (rápido, para
# cortar temprano si algo no compila) y después la build completa
# (bundles .deb + AppImage vía tauri.conf.json, más el binario suelto en
# src-tauri/target/release/explorador).
#
# Esto solo genera el binario/los bundles — no lo instala ni lo registra
# en el sistema. Para eso, después de esta build corré ./install.sh (o
# pasale --install acá para hacer las dos cosas de una).
#
# Uso:
#   ./build.sh                  build completa con bundles
#   ./build.sh --no-bundle      solo el binario release, sin empaquetar (más rápido)
#   ./build.sh --install        build completa + instala/actualiza la app del sistema
#   ./build.sh --no-bundle --install   ídem pero sin bundles (lo más rápido para iterar)
set -euo pipefail
cd "$(dirname "$0")"

no_bundle=false
install=false
for arg in "$@"; do
  case "$arg" in
    --no-bundle) no_bundle=true ;;
    --install) install=true ;;
    *) echo "Argumento desconocido: $arg" >&2; exit 1 ;;
  esac
done

echo "== Tipos del frontend (tsc) =="
npx tsc --noEmit

echo "== Tipos de Rust (cargo check) =="
(cd src-tauri && cargo check)

echo "== Build =="
if $no_bundle; then
  npm run tauri build -- --no-bundle
else
  npm run tauri build
fi

echo
echo "Listo."
echo "  Binario:  src-tauri/target/release/explorador"
if ! $no_bundle; then
  echo "  Bundles:  src-tauri/target/release/bundle/"
fi

if $install; then
  echo
  ./install.sh
else
  echo
  echo "Para que quede registrada en el menú de aplicaciones: ./install.sh"
fi
