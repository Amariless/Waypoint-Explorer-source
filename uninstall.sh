#!/usr/bin/env bash
# Deshace exactamente lo que hizo install.sh — borra el binario, el
# .desktop y los íconos que se copiaron, nada más.
set -euo pipefail

rm -f "$HOME/.local/bin/waypoint-explorer" "$HOME/.local/bin/explorador-gtk"
rm -f "$HOME/.local/share/applications/com.waypoint.explorer.desktop" "$HOME/.local/share/applications/com.explorador.app.desktop"
rm -f "$HOME/.local/share/dbus-1/services/org.freedesktop.FileManager1.service"
for size in 32x32 128x128 256x256 512x512; do
  rm -f "$HOME/.local/share/icons/hicolor/$size/apps/waypoint-explorer.png"
done

update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
gtk-update-icon-cache "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
kbuildsycoca6 2>/dev/null || true

echo "Desinstalado."
