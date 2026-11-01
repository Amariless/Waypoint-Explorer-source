#!/usr/bin/env bash
# Arma una build de verdad de Waypoint Explorer (GTK4 + relm4, workspace de
# Cargo en la raíz del repo — core/ + app/). Reemplaza a la vieja versión
# Tauri (borrada; recuperable del historial de git si hiciera falta).
#
# Esto solo genera el binario — no lo instala ni lo registra en el
# sistema. Para eso, después de esta build corré ./install.sh (o pasale
# --install acá para hacer las dos cosas de una).
#
# Uso:
#   ./build.sh                  cargo check (rápido, corta temprano) + build release
#   ./build.sh --install        build + instala/actualiza la app del sistema
set -euo pipefail
cd "$(dirname "$0")"

install=false
for arg in "$@"; do
  case "$arg" in
    --install) install=true ;;
    *) echo "Argumento desconocido: $arg" >&2; exit 1 ;;
  esac
done

echo "== Tipos (cargo check) =="
cargo check

echo "== Build release =="
cargo build --release

echo
echo "Listo."
echo "  Binario:  target/release/waypoint-explorer"

if $install; then
  echo
  ./install.sh
else
  echo
  echo "Para que quede registrada en el menú de aplicaciones: ./install.sh"
fi
