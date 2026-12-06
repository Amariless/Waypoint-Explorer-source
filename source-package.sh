#!/usr/bin/env bash
# Arma el paquete de código fuente que se publica junto a cada release
# (waypoint-explorer-source.tar.gz). Solo entra lo que está en la lista de abajo,
# tomado del último commit: las notas de trabajo, el banco de pruebas y demás
# archivos internos del repositorio privado no se publican.
#
# Uso:  ./source-package.sh <carpeta-de-salida>
set -euo pipefail
cd "$(dirname "$0")"

OUT="${1:?Uso: ./source-package.sh <carpeta-de-salida>}"
NAME="waypoint-explorer-source"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

mkdir -p "$TMP/$NAME" "$OUT"
git archive HEAD Cargo.toml Cargo.lock core app icons build.sh install.sh uninstall.sh LICENSE CREDITOS.md | tar -x -C "$TMP/$NAME"
# El README del paquete es otro: el de la raíz es la guía interna del repositorio.
git show HEAD:docs/README-codigo-fuente.md > "$TMP/$NAME/README.md"
tar -czf "$OUT/$NAME.tar.gz" -C "$TMP" "$NAME"
echo "$OUT/$NAME.tar.gz"
