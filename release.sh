#!/usr/bin/env bash
# Publica la build actual como release del repo PÚBLICO de distribución
# (el que consulta el actualizador de la app, ver app/src/updater.rs).
#
# Uso:  ./release.sh ["notas de la versión"]
#       ./release.sh --puente ["notas"]   (ver abajo)
#       ./release.sh --sin-paquetes ["notas"]   (solo el tar.gz: sin AppImage, .deb ni .rpm; no necesita Docker)
#
# La versión sale de app/Cargo.toml (`version = "0.2.0"` -> etiqueta `v0.2.0`): subirla ANTES de
# publicar. Una versión ya publicada no se pisa.
#
# --puente: las copias anteriores a v0.2.0 solo reconocen etiquetas `build-<número>`. Con esta opción
# la release sale con la etiqueta vieja (`build-<segundos Unix>`) pero titulada `v<versión>`, para que
# esas copias puedan actualizarse una última vez; desde ahí la app ya entiende `vX.Y.Z`. Se usa una
# sola vez (en el cambio de esquema); el resto de las releases van sin la opción.
# Requiere: gh (GitHub CLI) con sesión iniciada, y que el repo público exista. Para el AppImage y el .rpm,
# Docker (ver packaging/LEEME.md).
#
# Firma: la clave de actualizaciones (formato Tauri, `tauri signer generate`) se busca en
# ~/.tauri/waypoint-updater.key (o WAYPOINT_UPDATER_KEY); se firman el paquete y el AppImage con
# packaging/sign.sh (tauri signer, o minisign/rsign como reserva). Contraseña, si tiene, en
# TAURI_SIGNING_PRIVATE_KEY_PASSWORD. La clave pública va en app/updater.pub. Sin clave pública ahí, o sin
# clave privada, la publicación se DETIENE (salvo WAYPOINT_ALLOW_UNSIGNED=1, solo para pruebas).
#
# Binario: con paquetes, el programa sale del contenedor de packaging/appimage (glibc 2.35, así el tar.gz,
# el .deb y el .rpm no piden la glibc de esta máquina); con --sin-paquetes, de esta máquina.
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
PACKAGES=1
while [ "${1:-}" = "--puente" ] || [ "${1:-}" = "--sin-paquetes" ]; do
  case "$1" in --puente) BRIDGE=1 ;; --sin-paquetes) PACKAGES=0 ;; esac
  shift
done
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml | head -1)
# Notas: el argumento, o docs/release-notes/v<version>.md si existe.
if [ -n "${1:-}" ]; then NOTES="$1"; elif [ -f "docs/release-notes/v$VERSION.md" ]; then NOTES="$(cat "docs/release-notes/v$VERSION.md")"; else NOTES="New version of Waypoint Explorer."; fi
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Versión no válida en app/Cargo.toml: '$VERSION'" >&2; exit 1; }

# Firma obligatoria: nada se publica si las copias instaladas no podrían comprobarla.
KEY="${WAYPOINT_UPDATER_KEY:-$HOME/.tauri/waypoint-updater.key}"
if [ "${WAYPOINT_ALLOW_UNSIGNED:-}" != 1 ]; then
  [ -n "$(tr -d '[:space:]' < app/updater.pub)" ] || { echo "Falta la clave pública de las actualizaciones: pega el contenido de waypoint-updater.key.pub en app/updater.pub y vuelve a correr." >&2; exit 1; }
  [ -f "$KEY" ] || { echo "No encuentro la clave de firma ($KEY). Créala con 'tauri signer generate' o indica WAYPOINT_UPDATER_KEY." >&2; exit 1; }
fi
export WAYPOINT_RELEASE=1

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
EXTRA=()
if [ "$PACKAGES" = 1 ]; then
  echo "== AppImage y binario (contenedor, glibc 2.35) =="
  packaging/appimage/build.sh "$TMP/appimage" >/dev/null
  cp "$TMP/appimage/Waypoint-Explorer-x86_64.AppImage" "$TMP/"
  BIN="$TMP/appimage/waypoint-explorer"
  [ -x "$BIN" ] || { echo "El contenedor no dejó el binario" >&2; exit 1; }
else
  echo "== Build release =="
  cargo build --release
  BIN="$PWD/target/release/waypoint-explorer"
fi

BUILD=$("$BIN" --build-number)
[ -n "$BUILD" ] || { echo "No pude leer el número de build del binario" >&2; exit 1; }
RUNNING=$("$BIN" --version | awk '{print $2}')
[ "$RUNNING" = "$VERSION" ] || { echo "El binario dice $RUNNING pero app/Cargo.toml dice $VERSION" >&2; exit 1; }
if [ "$BRIDGE" = 1 ]; then TAG="build-$BUILD"; else TAG="v$VERSION"; fi
if gh release view "$TAG" --repo "$DEPLOY_REPO" >/dev/null 2>&1 || gh release view "v$VERSION" --repo "$DEPLOY_REPO" >/dev/null 2>&1; then
  echo "La versión v$VERSION ya está publicada: sube la versión en app/Cargo.toml" >&2
  exit 1
fi

STAGE="$TMP/stage"
mkdir -p "$STAGE/icons"
cp "$BIN" "$STAGE/waypoint-explorer"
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
cp "$BIN" "$LEGACY_STAGE/explorador-gtk"
tar -czf "$TMP/$LEGACY_ASSET" -C "$LEGACY_STAGE" .

# .deb y .rpm desde ese mismo binario.
if [ "$PACKAGES" = 1 ]; then
  echo "== .deb y .rpm =="
  WAYPOINT_BIN="$BIN" packaging/native/build.sh "$TMP/native" >/dev/null
  cp "$TMP"/native/*.deb "$TMP"/native/*.rpm "$TMP/"
  rm -rf "$TMP/native"
  EXTRA=("Waypoint-Explorer-x86_64.AppImage" "waypoint-explorer_${VERSION}_amd64.deb" "waypoint-explorer-${VERSION}-1.x86_64.rpm")
fi

# Firmas (formato Tauri): solo del paquete y del AppImage, que son lo que baja el actualizador.
SIGN_FILES=("$ASSET")
[ "$PACKAGES" = 1 ] && SIGN_FILES+=("Waypoint-Explorer-x86_64.AppImage")
SIGS=()
if [ -f "$KEY" ]; then
  for f in "${SIGN_FILES[@]}"; do
    packaging/sign.sh "$TMP/$f" "$KEY"
    SIGS+=("$TMP/$f.sig")
  done
else
  echo "Aviso: sin clave de firma (WAYPOINT_ALLOW_UNSIGNED=1); se publica solo con sumas SHA-256." >&2
fi

# Código fuente (del último commit), para el apartado "Source code" de la página pública.
./source-package.sh "$TMP" >/dev/null

# Sumas SHA-256 de todo lo que se sube: el actualizador de la app comprueba el paquete contra esto
# antes de instalarlo (ver verify_download en app/src/updater.rs).
(cd "$TMP" && sha256sum "$ASSET" "$LEGACY_ASSET" waypoint-explorer-source.tar.gz "${EXTRA[@]}" > SHA256SUMS)

UPLOAD=("$TMP/$ASSET" "$TMP/$LEGACY_ASSET" "$TMP/waypoint-explorer-source.tar.gz" "$TMP/SHA256SUMS" "${SIGS[@]}")
for f in "${EXTRA[@]}"; do UPLOAD+=("$TMP/$f"); done
gh release create "$TAG" ${WAYPOINT_DRAFT:+--draft} "${UPLOAD[@]}" --repo "$DEPLOY_REPO" --title "v$VERSION" --notes "$NOTES"
echo "Publicado: v$VERSION (etiqueta $TAG) en $DEPLOY_REPO"
