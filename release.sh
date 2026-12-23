#!/usr/bin/env bash
# Publica la build actual como release del repo PÚBLICO de distribución
# (el que consulta el actualizador de la app, ver app/src/updater.rs).
#
# Uso:  ./release.sh ["notas de la versión"]
#       ./release.sh --puente ["notas"]   (ver abajo)
#
# La versión sale de app/Cargo.toml (`version = "0.2.0"` -> etiqueta `v0.2.0`): subirla ANTES de
# publicar. Una versión ya publicada no se pisa.
#
# --puente: las copias anteriores a v0.2.0 solo reconocen etiquetas `build-<número>`. Con esta opción
# la release sale con la etiqueta vieja (`build-<segundos Unix>`) pero titulada `v<versión>`, para que
# esas copias puedan actualizarse una última vez; desde ahí la app ya entiende `vX.Y.Z`. Se usa una
# sola vez (en el cambio de esquema); el resto de las releases van sin la opción.
# Requiere: gh (GitHub CLI) con sesión iniciada, y que el repo público exista.
#
# El paquete es PLANO (sin carpeta contenedora): el actualizador de la app
# espera encontrar `waypoint-explorer` en la raíz del tar.gz. Además del
# binario lleva los íconos y los scripts de instalar/desinstalar, para que
# una instalación nueva se haga desde el mismo archivo.
set -euo pipefail
cd "$(dirname "$0")"

DEPLOY_REPO="Amariless/Waypoint-Explorer"
ASSET="waypoint-explorer-linux-x86_64.tar.gz"
BRIDGE=0
if [ "${1:-}" = "--puente" ]; then BRIDGE=1; shift; fi
NOTES="${1:-Nueva versión de Waypoint Explorer.}"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml | head -1)
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Versión no válida en app/Cargo.toml: '$VERSION'" >&2; exit 1; }

echo "== Build release =="
cargo build --release

BUILD=$(target/release/waypoint-explorer --build-number)
[ -n "$BUILD" ] || { echo "No pude leer el número de build del binario" >&2; exit 1; }
RUNNING=$(target/release/waypoint-explorer --version | awk '{print $2}')
[ "$RUNNING" = "$VERSION" ] || { echo "El binario dice $RUNNING pero app/Cargo.toml dice $VERSION" >&2; exit 1; }
if [ "$BRIDGE" = 1 ]; then TAG="build-$BUILD"; else TAG="v$VERSION"; fi
if gh release view "$TAG" --repo "$DEPLOY_REPO" >/dev/null 2>&1 || gh release view "v$VERSION" --repo "$DEPLOY_REPO" >/dev/null 2>&1; then
  echo "La versión v$VERSION ya está publicada: sube la versión en app/Cargo.toml" >&2
  exit 1
fi

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
STAGE="$TMP/stage"
mkdir -p "$STAGE/icons"
cp target/release/waypoint-explorer "$STAGE/"
cp LICENSE CREDITOS.md "$STAGE/"
for size in 32x32 128x128 256x256 512x512; do cp "icons/$size.png" "$STAGE/icons/"; done
# install.sh/uninstall.sh del repo, adaptados al paquete (binario al lado).
sed 's#BIN_SRC="target/release/waypoint-explorer"#BIN_SRC="waypoint-explorer"#; s#Corre primero: ./build.sh#Este paquete está incompleto#; s#./uninstall.sh#./desinstalar.sh#' install.sh > "$STAGE/instalar.sh"
sed 's#./uninstall.sh#./desinstalar.sh#' uninstall.sh > "$STAGE/desinstalar.sh"
chmod +x "$STAGE/instalar.sh" "$STAGE/desinstalar.sh" "$STAGE/waypoint-explorer"
tar -czf "$TMP/$ASSET" -C "$STAGE" .
# Compatibilidad con versiones instaladas cuando la app se llamaba "Explorador":
# su actualizador busca este nombre de archivo y un binario `explorador-gtk` adentro.
# Se puede quitar cuando ya no quede ninguna instalación vieja.
LEGACY_ASSET="explorador-gtk-linux-x86_64.tar.gz"
LEGACY_STAGE="$TMP/legacy"
mkdir -p "$LEGACY_STAGE"
cp target/release/waypoint-explorer "$LEGACY_STAGE/explorador-gtk"
tar -czf "$TMP/$LEGACY_ASSET" -C "$LEGACY_STAGE" .

# Código fuente (del último commit), para el apartado "Source code" de la página pública.
./source-package.sh "$TMP" >/dev/null

# Sumas SHA-256 de todo lo que se sube: el actualizador de la app comprueba el paquete contra esto
# antes de instalarlo (ver verify_download en app/src/updater.rs).
(cd "$TMP" && sha256sum "$ASSET" "$LEGACY_ASSET" waypoint-explorer-source.tar.gz > SHA256SUMS)

gh release create "$TAG" "$TMP/$ASSET" "$TMP/$LEGACY_ASSET" "$TMP/waypoint-explorer-source.tar.gz" "$TMP/SHA256SUMS" --repo "$DEPLOY_REPO" --title "v$VERSION" --notes "$NOTES"
echo "Publicado: v$VERSION (etiqueta $TAG) en $DEPLOY_REPO"
