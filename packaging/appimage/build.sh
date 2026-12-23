#!/usr/bin/env bash
# Construye el AppImage dentro de un contenedor con base vieja. No instala nada en el sistema.
# Uso: packaging/appimage/build.sh [carpeta-de-salida]     (por defecto: ./dist-appimage)
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
out="$(realpath -m "${1:-$root/dist-appimage}")"
mkdir -p "$out"
docker build -t waypoint-appimage-base "$root/packaging/appimage"
# El codigo va en una copia de solo lectura y el target se queda en un volumen: no se ensucia el repo.
docker run --rm --cpus "${APPIMAGE_CPUS:-4}" \
  -v "$root":/src:ro \
  -v waypoint-appimage-target:/work/target \
  -v waypoint-appimage-cargo:/root/.cargo/registry \
  -v "$out":/out \
  -e WAYPOINT_RELEASE -e WAYPOINT_ALLOW_UNSIGNED \
  -e HOST_UID="$(id -u)" -e HOST_GID="$(id -g)" \
  waypoint-appimage-base bash /src/packaging/appimage/inside.sh
echo "Listo: $out"
