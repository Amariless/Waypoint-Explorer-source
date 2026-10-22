#!/usr/bin/env bash
# Publica la build actual como release del repo PÚBLICO de distribución
# (el que consulta el actualizador de la app, ver app/src/updater.rs).
#
# Uso:  ./release.sh ["notas de la versión"]
# Requiere: gh (GitHub CLI) con sesión iniciada, y que el repo público exista.
#
# El paquete es PLANO (sin carpeta contenedora): el actualizador de la app
# espera encontrar `explorador-gtk` en la raíz del tar.gz. Además del
# binario lleva los íconos y los scripts de instalar/desinstalar, para que
# una instalación nueva se haga desde el mismo archivo.
set -euo pipefail
cd "$(dirname "$0")"

DEPLOY_REPO="Amariless/explorador-releases"
ASSET="explorador-gtk-linux-x86_64.tar.gz"
NOTES="${1:-Nueva build de Explorador.}"

echo "== Build release =="
cargo build --release

BUILD=$(target/release/explorador-gtk --build-number)
[ -n "$BUILD" ] || { echo "No pude leer el número de build del binario" >&2; exit 1; }

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
STAGE="$TMP/stage"
mkdir -p "$STAGE/icons"
cp target/release/explorador-gtk "$STAGE/"
for size in 32x32 128x128 256x256 512x512; do cp "icons/$size.png" "$STAGE/icons/"; done
# install.sh/uninstall.sh del repo, adaptados al paquete (binario al lado).
sed 's#BIN_SRC="target/release/explorador-gtk"#BIN_SRC="explorador-gtk"#; s#Corré primero: ./build.sh#Este paquete está incompleto#' install.sh > "$STAGE/instalar.sh"
sed 's#./uninstall.sh#./desinstalar.sh#' uninstall.sh > "$STAGE/desinstalar.sh"
chmod +x "$STAGE/instalar.sh" "$STAGE/desinstalar.sh" "$STAGE/explorador-gtk"
tar -czf "$TMP/$ASSET" -C "$STAGE" .

gh release create "build-$BUILD" "$TMP/$ASSET" --repo "$DEPLOY_REPO" --title "Build $BUILD" --notes "$NOTES"
echo "Publicado: build-$BUILD en $DEPLOY_REPO"
