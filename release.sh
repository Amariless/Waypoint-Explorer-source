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
# Firma: si existe la clave de actualizaciones (~/.tauri/waypoint-updater.key, formato Tauri) se firman el
# paquete y el AppImage con minisign (`<archivo>.sig`, base64 como los escribe Tauri). Hace falta `minisign`
# (o `rsign`) o `cargo tauri signer`. La contraseña de la clave, si tiene, va en
# TAURI_SIGNING_PRIVATE_KEY_PASSWORD. La clave pública va en app/updater.pub; si ahí hay una clave y no se
# puede firmar, la publicación se detiene (las copias instaladas no aceptarían una actualización sin firma).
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

# AppImage (base vieja, corre en cualquier sistema con glibc 2.35 o más nueva), .deb y .rpm.
EXTRA=()
if [ "$PACKAGES" = 1 ]; then
  echo "== AppImage =="
  packaging/appimage/build.sh "$TMP/appimage" >/dev/null
  cp "$TMP/appimage/Waypoint-Explorer-x86_64.AppImage" "$TMP/"
  echo "== .deb y .rpm =="
  packaging/native/build.sh "$TMP/native" >/dev/null
  cp "$TMP"/native/*.deb "$TMP"/native/*.rpm "$TMP/"
  rm -rf "$TMP/appimage" "$TMP/native"
  EXTRA=("Waypoint-Explorer-x86_64.AppImage" "waypoint-explorer_${VERSION}_amd64.deb" "waypoint-explorer-${VERSION}-1.x86_64.rpm")
fi

# Firmas minisign (formato Tauri): solo del paquete y del AppImage, que son lo que baja el actualizador.
KEY="${WAYPOINT_UPDATER_KEY:-$HOME/.tauri/waypoint-updater.key}"
SIGN_FILES=("$ASSET")
[ "$PACKAGES" = 1 ] && SIGN_FILES+=("Waypoint-Explorer-x86_64.AppImage")
SIGS=()
if [ -f "$KEY" ]; then
  KEYTMP="$TMP/clave.minisign"
  ( umask 077; base64 -d < "$KEY" > "$KEYTMP" )
  for f in "${SIGN_FILES[@]}"; do
    if command -v minisign >/dev/null; then
      printf '%s\n' "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" | minisign -S -s "$KEYTMP" -m "$TMP/$f" -x "$TMP/$f.minisig" >/dev/null
    elif command -v rsign >/dev/null; then
      printf '%s\n' "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" | rsign sign -s "$KEYTMP" -x "$TMP/$f.minisig" "$TMP/$f" >/dev/null
    else
      echo "Hay clave de firma pero no está minisign ni rsign instalado." >&2; exit 1
    fi
    base64 -w0 < "$TMP/$f.minisig" > "$TMP/$f.sig"; rm -f "$TMP/$f.minisig"
    SIGS+=("$TMP/$f.sig")
  done
  rm -f "$KEYTMP"
elif [ -n "$(tr -d '[:space:]' < app/updater.pub)" ]; then
  echo "app/updater.pub tiene una clave pública pero no encuentro la clave de firma ($KEY). Sin firma, las copias instaladas rechazarían la actualización." >&2
  exit 1
else
  echo "Aviso: sin clave de firma; se publica solo con sumas SHA-256." >&2
fi

# Código fuente (del último commit), para el apartado "Source code" de la página pública.
./source-package.sh "$TMP" >/dev/null

# Sumas SHA-256 de todo lo que se sube: el actualizador de la app comprueba el paquete contra esto
# antes de instalarlo (ver verify_download en app/src/updater.rs).
(cd "$TMP" && sha256sum "$ASSET" "$LEGACY_ASSET" waypoint-explorer-source.tar.gz "${EXTRA[@]}" > SHA256SUMS)

UPLOAD=("$TMP/$ASSET" "$TMP/$LEGACY_ASSET" "$TMP/waypoint-explorer-source.tar.gz" "$TMP/SHA256SUMS" "${SIGS[@]}")
for f in "${EXTRA[@]}"; do UPLOAD+=("$TMP/$f"); done
gh release create "$TAG" "${UPLOAD[@]}" --repo "$DEPLOY_REPO" --title "v$VERSION" --notes "$NOTES"
echo "Publicado: v$VERSION (etiqueta $TAG) en $DEPLOY_REPO"
